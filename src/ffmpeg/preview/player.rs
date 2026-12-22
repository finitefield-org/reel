//! SDL scales mouse events into the same logical coordinates as the picture
//! and bar, including when the window is letterboxed or fullscreen.
use super::*;
use sdl2::{
    audio::AudioSpecDesired, event::Event, keyboard::Keycode, mouse::MouseButton,
    pixels::PixelFormatEnum, rect::Rect, video::FullscreenType,
};
use std::{
    io::Read,
    sync::{
        atomic::AtomicBool,
        mpsc::{Receiver, TryRecvError, sync_channel},
    },
};

const RATE: u64 = 48000;
const BYTES_PER_SECOND: u64 = RATE * 4;

fn display_error(e: impl std::fmt::Display) -> ReelError {
    ReelError::Environment(format!("Preview window: {e}"))
}

// Bounded queues keep the decoder close to the playhead. Dropping the
// receivers on seek releases blocked workers and discards all stale data.
fn read_pipe(
    mut input: impl Read + Send + 'static,
    size: usize,
    capacity: usize,
    audio: bool,
) -> Receiver<Vec<u8>> {
    let (tx, rx) = sync_channel(capacity);
    std::thread::spawn(move || {
        loop {
            let mut data = vec![0; size];
            let mut used = 0;
            while used < size {
                match input.read(&mut data[used..]) {
                    Ok(0) | Err(_) => {
                        if audio && used >= 4 {
                            data.truncate(used / 4 * 4);
                            let _ = tx.send(data);
                        }
                        return;
                    }
                    Ok(n) => used += n,
                }
            }
            if tx.send(data).is_err() {
                return;
            }
        }
    });
    rx
}

struct Decoder {
    child: Running,
    _script: tempfile::TempPath,
    video: Receiver<Vec<u8>>,
    audio: Receiver<Vec<u8>>,
}

fn click(
    button: MouseButton,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    bar: u32,
    end: u64,
) -> Option<u64> {
    if x < 0 || x >= width as i32 || y < 0 || y >= (height + bar) as i32 {
        return None;
    }
    if button != MouseButton::Right && !(button == MouseButton::Left && y >= height as i32) {
        return None;
    }
    Some((x as f64 * end as f64 / width as f64).round() as u64)
}

pub(super) fn play(
    timeline: &ResolvedTimeline,
    ffmpeg: &Path,
    flag: FilterComplexFlag,
    start: DurationUs,
    duration: DurationUs,
    interrupted: &AtomicBool,
) -> Result<(), ReelError> {
    let sdl = sdl2::init().map_err(display_error)?;
    let video = sdl.video().map_err(display_error)?;
    let sound = sdl.audio().map_err(display_error)?;
    let audio = sound
        .open_queue::<i16, _>(
            None,
            &AudioSpecDesired {
                freq: Some(RATE as i32),
                channels: Some(2),
                samples: Some(1024),
            },
        )
        .map_err(display_error)?;
    let bar = bar::Bar::new(timeline, start, duration);
    let (w, h, b) = (
        timeline.output.width,
        timeline.output.height,
        bar.height() as u32,
    );
    let scale = video
        .display_usable_bounds(0)
        .map(|r| {
            (r.width() as f64 / w as f64)
                .min(r.height().saturating_sub(60) as f64 / (h + b) as f64)
                .min(1.)
        })
        .unwrap_or(1.);
    let window = video
        .window(
            "reel preview",
            (w as f64 * scale) as u32,
            ((h + b) as f64 * scale) as u32,
        )
        .position_centered()
        .resizable()
        .build()
        .map_err(display_error)?;
    let mut canvas = window.into_canvas().build().map_err(display_error)?;
    canvas.set_logical_size(w, h + b).map_err(display_error)?;
    let textures = canvas.texture_creator();
    let mut picture = textures
        .create_texture_streaming(PixelFormatEnum::IYUV, w, h)
        .map_err(display_error)?;
    let mut strip = textures
        .create_texture_streaming(PixelFormatEnum::RGB24, w, b)
        .map_err(display_error)?;
    let mut events = sdl.event_pump().map_err(display_error)?;
    let end = duration.as_micros();
    let fps = timeline.output.fps;
    let last = end.saturating_sub((1e6 / fps).ceil() as u64);
    let mut position = 0;
    let mut paused = false;
    let mut fullscreen = false;
    eprintln!(
        "Click bar: seek   Left/Right: 10s   Down/Up: 1m   Space: pause   F: fullscreen   Q: quit"
    );
    'seek: loop {
        audio.pause();
        audio.clear();
        let origin = DurationUs::from_micros(position);
        let (mut cmd, script) = stream_command(
            &mut timeline.clone(),
            ffmpeg,
            flag,
            start.saturating_add(origin),
            duration.saturating_sub(origin),
            Output::Window,
        )?;
        let mut child = Running(cmd.spawn().map_err(process_error)?);
        let mut decoder = Decoder {
            video: read_pipe(
                child.0.stdout.take().unwrap(),
                w as usize * h as usize * 3 / 2,
                4,
                false,
            ),
            audio: read_pipe(child.0.stderr.take().unwrap(), 4096, 64, true),
            child,
            _script: script,
        };
        let mut queued = 0u64;
        let mut frames = 0u64;
        let mut redraw = true;
        let mut eof = false;
        loop {
            if interrupted.load(Ordering::SeqCst) {
                return Err(ReelError::Interrupted);
            }
            for event in events.poll_iter() {
                let button_clicked = matches!(event, Event::MouseButtonDown {
                    mouse_btn: MouseButton::Left, x, y, ..
                } if bar.button().contains_point((x, y.saturating_sub(h as i32))));
                if button_clicked
                    || matches!(
                        event,
                        Event::KeyDown {
                            keycode: Some(Keycode::Space),
                            repeat: false,
                            ..
                        }
                    )
                {
                    paused = !paused;
                    if paused {
                        audio.pause();
                    }
                    redraw = true;
                    continue;
                }
                let jump = match event {
                    Event::Quit { .. }
                    | Event::KeyDown {
                        keycode: Some(Keycode::Q | Keycode::Escape),
                        ..
                    } => return Ok(()),
                    Event::KeyDown {
                        keycode: Some(Keycode::F),
                        repeat: false,
                        ..
                    } => {
                        fullscreen = !fullscreen;
                        canvas
                            .window_mut()
                            .set_fullscreen(if fullscreen {
                                FullscreenType::Desktop
                            } else {
                                FullscreenType::Off
                            })
                            .map_err(display_error)?;
                        redraw = true;
                        None
                    }
                    Event::KeyDown {
                        keycode: Some(key), ..
                    } => {
                        let seconds = match key {
                            Keycode::Left => -10,
                            Keycode::Right => 10,
                            Keycode::Down => -60,
                            Keycode::Up => 60,
                            Keycode::PageDown => -600,
                            Keycode::PageUp => 600,
                            _ => continue,
                        };
                        Some(position.saturating_add_signed(seconds * 1_000_000))
                    }
                    Event::MouseButtonDown {
                        mouse_btn, x, y, ..
                    } => click(mouse_btn, x, y, w, h, b, end),
                    Event::Window { .. } => {
                        redraw = true;
                        None
                    }
                    _ => None,
                };
                if let Some(to) = jump {
                    position = to.min(last);
                    continue 'seek;
                }
            }
            while !eof && audio.size() < BYTES_PER_SECOND as u32 / 2 {
                match decoder.audio.try_recv() {
                    Ok(bytes) => {
                        let samples: Vec<_> = bytes
                            .chunks_exact(2)
                            .map(|p| i16::from_le_bytes([p[0], p[1]]))
                            .collect();
                        audio.queue_audio(&samples).map_err(display_error)?;
                        queued += bytes.len() as u64;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => eof = true,
                }
            }
            // Drive video and the time display from consumed PCM, never wall time.
            let elapsed = (queued - audio.size() as u64) * 1_000_000 / BYTES_PER_SECOND;
            position = (origin.as_micros() + elapsed).min(end);
            let due = (elapsed as f64 * fps / 1e6).floor() as u64;
            while frames <= due {
                let Ok(frame) = decoder.video.try_recv() else {
                    break;
                };
                picture
                    .update(None, &frame, w as usize)
                    .map_err(display_error)?;
                frames += 1;
                redraw = true;
            }
            if redraw {
                canvas.clear();
                if frames > 0 {
                    canvas
                        .copy(&picture, None, Rect::new(0, 0, w, h))
                        .map_err(display_error)?;
                }
                strip
                    .update(None, &bar.frame(position, Some(paused)), 3 * w as usize)
                    .map_err(display_error)?;
                canvas
                    .copy(&strip, None, Rect::new(0, h as i32, w, b))
                    .map_err(display_error)?;
                canvas.present();
                redraw = false;
            }
            if !paused && frames > 0 && audio.status() == sdl2::audio::AudioStatus::Paused {
                audio.resume();
            }
            if eof
                && (audio.size() == 0 || frames == 0)
                && let Some(status) = decoder.child.0.try_wait().map_err(process_error)?
            {
                if !status.success() || queued == 0 || frames == 0 {
                    return Err(ReelError::FfmpegFailed {
                        code: status.code(),
                        message: "cannot decode preview".into(),
                    });
                }
                if audio.size() == 0 {
                    return Ok(());
                }
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn click_targets_preview_time_only_inside_bar() {
        let target = |x, y| click(MouseButton::Left, x, y, 1280, 720, 66, 120_000_000);
        assert_eq!(target(960, 740), Some(90_000_000));
        assert_eq!(target(0, 720), Some(0));
        assert_eq!(target(960, 719), None);
        assert_eq!(target(640, 786), None);
        assert_eq!(target(-1, 755), None);
        assert_eq!(target(1280, 740), None);
    }
}
