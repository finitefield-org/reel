//! Generate a narrow RGB strip for ffplay. No system fonts or drawtext required.
use super::*;
use std::io::Write;

pub(super) struct Bar {
    width: usize,
    scale: usize,
    total: u64,
    marks: Vec<usize>,
    fps: f64,
}

const PANEL: [u8; 3] = [16, 23, 35];
const PLAYED: [u8; 3] = [54, 217, 199];
const MARK: [u8; 3] = [255, 190, 66];
const WHITE: [u8; 3] = [242, 248, 255];

impl Bar {
    pub(super) fn new(
        timeline: &ResolvedTimeline,
        start: DurationUs,
        duration: DurationUs,
    ) -> Self {
        let width = timeline.output.width as usize;
        let mut bar = Self {
            width,
            scale: (width / 400).max(1),
            total: duration.as_micros(),
            fps: timeline.output.fps,
            marks: vec![],
        };
        let mut time = DurationUs::ZERO;
        for clip in &timeline.clips {
            if time > start && time < start.saturating_add(duration) {
                bar.marks
                    .push(bar.x(time.saturating_sub(start).as_micros()));
            }
            time = time.saturating_add(super::clip_step(clip));
        }
        bar
    }

    fn x(&self, us: u64) -> usize {
        ((us as f64 / self.total as f64) * (self.width - 1) as f64).round() as usize
    }

    pub(super) fn height(&self) -> usize {
        22 * self.scale
    }

    pub(super) fn write(
        &self,
        mut pipe: impl Write,
        offset: DurationUs,
        length: DurationUs,
    ) -> io::Result<()> {
        let frames = (length.as_micros() as f64 * self.fps / 1e6).ceil() as u64;
        for n in 0..frames {
            let us = offset.as_micros() + (n as f64 * 1e6 / self.fps).round() as u64;
            pipe.write_all(&self.frame(us.min(self.total)))?;
        }
        Ok(())
    }

    pub(super) fn frame(&self, us: u64) -> Vec<u8> {
        let w = self.width;
        let s = self.scale;
        let mut pixels = PANEL.repeat(w * self.height());
        let mut rect = |x: usize, y: usize, width: usize, height: usize, color: [u8; 3]| {
            for row in y..y + height {
                for pixel in pixels[3 * (row * w + x.min(w))..3 * (row * w + (x + width).min(w))]
                    .chunks_exact_mut(3)
                {
                    pixel.copy_from_slice(&color);
                }
            }
        };
        let head = self.x(us);
        rect(0, 4 * s, w, 2 * s, [70, 85, 106]);
        rect(0, 4 * s, head, 2 * s, PLAYED);
        for &x in &self.marks {
            rect(x.saturating_sub(s / 2), 2 * s, s, 6 * s, MARK);
        }
        for y in 0..6 * s {
            let dy = y as f64 + 0.5 - (3 * s) as f64;
            let radius = (((3 * s).pow(2) as f64 - dy * dy).sqrt().round()) as usize;
            rect(head.saturating_sub(radius), 2 * s + y, 2 * radius, 1, WHITE);
        }
        let clock = |us| {
            let t = us / 1_000_000;
            format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
        };
        let current = clock(us);
        let text = format!("{} / {}", current, clock(self.total));
        let left = w.saturating_sub((6 * text.len() - 1) * s) / 2;
        for (i, c) in text.bytes().enumerate() {
            let color = if i < current.len() {
                WHITE
            } else {
                [165, 183, 204]
            };
            for (row, bits) in glyph(c).iter().enumerate() {
                for col in 0..5 {
                    if bits & (16 >> col) != 0 {
                        rect(left + (6 * i + col) * s, (11 + row) * s, s, s, color);
                    }
                }
            }
        }
        pixels
    }
}

// Five-bit rows, ordered from top to bottom.
fn glyph(c: u8) -> [u8; 7] {
    match c {
        b'0' => [14, 17, 17, 17, 17, 17, 14],
        b'1' => [4, 12, 4, 4, 4, 4, 14],
        b'2' => [14, 17, 1, 2, 4, 8, 31],
        b'3' => [30, 1, 1, 14, 1, 1, 30],
        b'4' => [2, 6, 10, 18, 31, 2, 2],
        b'5' => [31, 16, 16, 30, 1, 1, 30],
        b'6' => [14, 16, 16, 30, 17, 17, 14],
        b'7' => [31, 1, 2, 4, 8, 8, 8],
        b'8' => [14, 17, 17, 14, 17, 17, 14],
        b'9' => [14, 17, 17, 15, 1, 1, 14],
        b':' => [0, 4, 4, 0, 4, 4, 0],
        b'/' => [1, 1, 2, 4, 8, 16, 16],
        _ => [0; 7],
    }
}
