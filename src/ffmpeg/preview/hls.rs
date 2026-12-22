//! Serve an on-demand VOD playlist on loopback. ffplay can seek to any
//! segment without waiting for the preceding timeline to be rendered.
use std::io::Read;
use std::sync::atomic::AtomicBool;

use tiny_http::{Header, Method, Response, Server};

use super::*;

const SEGMENT_US: u64 = 2_000_000;

fn playlist(duration: DurationUs) -> String {
    let mut text = String::from(
        "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:2\n#EXT-X-PLAYLIST-TYPE:VOD\n",
    );
    for index in 0..duration.as_micros().div_ceil(SEGMENT_US) {
        let len = (duration.as_micros() - index * SEGMENT_US).min(SEGMENT_US);
        text.push_str(&format!("#EXTINF:{:.6},\n{index}.ts\n", len as f64 / 1e6));
    }
    text.push_str("#EXT-X-ENDLIST\n");
    text
}

struct Session<'a> {
    timeline: &'a ResolvedTimeline,
    ffmpeg: &'a Path,
    flag: FilterComplexFlag,
    start: DurationUs,
    duration: DurationUs,
    interrupted: &'a AtomicBool,
    player: Running,
}

impl Session<'_> {
    fn stopped(&mut self) -> Result<bool, ReelError> {
        if self.interrupted.load(Ordering::SeqCst) {
            return Err(ReelError::Interrupted);
        }
        match self.player.0.try_wait().map_err(process_error)? {
            Some(exit) if !exit.success() => {
                Err(ReelError::Environment(format!("ffplay exited with {exit}")))
            }
            status => Ok(status.is_some()),
        }
    }

    fn segment(&mut self, offset: DurationUs) -> Result<Option<Vec<u8>>, ReelError> {
        let length = self
            .duration
            .saturating_sub(offset)
            .min(DurationUs::from_micros(SEGMENT_US));
        let bar = bar::Bar::new(self.timeline, self.start, self.duration);
        let (mut cmd, _script) = stream_command(
            &mut self.timeline.clone(),
            self.ffmpeg,
            self.flag,
            self.start.saturating_add(offset),
            length,
            Output::Hls(&bar),
        )?;
        // Give each independently encoded segment its position on the same clock.
        // PCM avoids encoder priming gaps where two segments meet.
        cmd.args([
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-tune",
            "zerolatency",
            "-pix_fmt",
            "yuv420p",
            "-crf",
            "23",
            "-g",
            "12",
            "-c:a",
            "pcm_bluray",
            "-ar",
            "48000",
            "-ac",
            "2",
            "-output_ts_offset",
            &offset.to_ffmpeg_seconds(),
            "-muxdelay",
            "0",
            "-mpegts_m2ts_mode",
            "1",
            "-f",
            "mpegts",
            "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
        let mut encoder = Running(cmd.spawn().map_err(process_error)?);
        let input = encoder.0.stdin.take().expect("piped bar");
        let writer = std::thread::spawn(move || bar.write(input, offset, length));
        let mut pipe = encoder.0.stdout.take().expect("piped segment");
        let reader = std::thread::spawn(move || {
            let mut data = Vec::new();
            pipe.read_to_end(&mut data).map(|_| data)
        });
        loop {
            if self.stopped()? {
                return Ok(None);
            }
            if let Some(exit) = encoder.0.try_wait().map_err(process_error)? {
                let data = reader
                    .join()
                    .map_err(|_| process_error(io::Error::other("segment reader failed")))?
                    .map_err(process_error)?;
                if !exit.success() || data.is_empty() {
                    return Err(ReelError::FfmpegFailed {
                        code: exit.code(),
                        message: format!("cannot generate preview at {offset}s"),
                    });
                }
                writer
                    .join()
                    .map_err(|_| process_error(io::Error::other("bar writer failed")))?
                    .or_else(|e| {
                        if e.kind() == io::ErrorKind::BrokenPipe {
                            Ok(())
                        } else {
                            Err(e)
                        }
                    })
                    .map_err(process_error)?;
                return Ok(Some(data));
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }
}

pub(super) fn play(
    timeline: &ResolvedTimeline,
    ffmpeg: &Path,
    flag: FilterComplexFlag,
    player: &Path,
    start: DurationUs,
    duration: DurationUs,
    interrupted: &AtomicBool,
) -> Result<(), ReelError> {
    let server = Server::http("127.0.0.1:0").map_err(|err| process_error(io::Error::other(err)))?;
    let token = getrandom::u64().map_err(|e| process_error(io::Error::other(e.to_string())))?;
    let prefix = format!("/{token:016x}/");
    let url = format!("http://{}{prefix}index.m3u8", server.server_addr());
    let child = Command::new(player)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-autoexit",
            "-window_title",
            "reel preview",
            "-bytes",
            "0",
            "-http_persistent",
            "0",
            "-http_multiple",
            "0",
            "-analyzeduration",
            "200000",
            "-probesize",
            "131072",
            "-i",
            &url,
        ])
        .stdin(Stdio::null())
        .spawn()
        .map_err(|err| {
            ReelError::Environment(format!(
                "cannot start {}: {err}. Install ffplay or pass --ffplay PATH",
                player.display()
            ))
        })?;
    let mut session = Session {
        timeline,
        ffmpeg,
        flag,
        start,
        duration,
        interrupted,
        player: Running(child),
    };
    eprintln!("Right-click: seek   Left/Right: 10s   Down/Up: 1m   Space: pause   Q: quit");
    while !session.stopped()? {
        let Some(req) = server
            .recv_timeout(Duration::from_millis(40))
            .map_err(process_error)?
        else {
            continue;
        };
        let name = req
            .url()
            .strip_prefix(&prefix)
            .filter(|_| req.method() == &Method::Get);
        let (mime, data) = if name == Some("index.m3u8") {
            (
                "application/vnd.apple.mpegurl",
                playlist(duration).into_bytes(),
            )
        } else if let Some(offset) = name
            .and_then(|s| s.strip_suffix(".ts"))
            .and_then(|s| s.parse::<u64>().ok())
            .and_then(|n| n.checked_mul(SEGMENT_US))
            .filter(|&offset| offset < duration.as_micros())
        {
            let Some(data) = session.segment(DurationUs::from_micros(offset))? else {
                break;
            };
            ("video/mp2t", data)
        } else {
            let _ = req.respond(Response::empty(404));
            continue;
        };
        // Seeking can abandon a request while its response is being written.
        let _ = req.respond(
            Response::from_data(data)
                .with_header(Header::from_bytes("Content-Type", mime).unwrap()),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_preserves_partial_end_without_an_extra_segment() {
        let list = playlist(DurationUs::from_micros(4_500_000));
        assert!(list.ends_with("#EXTINF:0.500000,\n2.ts\n#EXT-X-ENDLIST\n"));
        assert_eq!(
            playlist(DurationUs::from_micros(4_000_000))
                .matches("#EXTINF")
                .count(),
            2
        );
    }
}
