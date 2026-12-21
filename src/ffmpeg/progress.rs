use crate::scenario::duration::DurationUs;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ProgressState {
    pub out_time: DurationUs,
    pub speed: Option<String>,
    pub finished: bool,
}

impl ProgressState {
    /// Parses a single `key=value` line emitted by `ffmpeg -progress pipe:1`.
    /// Returns `true` when the line completes a progress block (`progress=continue|end`).
    pub fn apply_line(&mut self, line: &str) -> bool {
        let Some((key, value)) = line.trim().split_once('=') else {
            return false;
        };
        match key {
            "out_time_us" => {
                if let Ok(us) = value.parse::<u64>() {
                    self.out_time = DurationUs::from_micros(us);
                }
            }
            "out_time_ms" => {
                // Note: ffmpeg historically writes microseconds under `out_time_ms` too.
                if let Ok(us) = value.parse::<u64>() {
                    self.out_time = DurationUs::from_micros(us);
                }
            }
            "speed" => {
                let trimmed = value.trim();
                if !trimmed.is_empty() && trimmed != "N/A" {
                    self.speed = Some(trimmed.to_string());
                }
            }
            "progress" => {
                if value == "end" {
                    self.finished = true;
                }
                return true;
            }
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_blocks() {
        let mut st = ProgressState::default();
        assert!(!st.apply_line("out_time_us=2500000"));
        assert!(!st.apply_line("speed=2.4x"));
        assert!(st.apply_line("progress=continue"));
        assert_eq!(st.out_time.as_micros(), 2_500_000);
        assert_eq!(st.speed.as_deref(), Some("2.4x"));
        assert!(!st.finished);

        assert!(st.apply_line("progress=end"));
        assert!(st.finished);
    }
}
