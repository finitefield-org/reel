use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, de};

/// Exact duration/timestamp stored in microseconds to avoid floating-point drift.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DurationUs(u64);

impl DurationUs {
    pub const ZERO: Self = Self(0);

    pub const fn from_micros(micros: u64) -> Self {
        Self(micros)
    }

    pub const fn as_micros(self) -> u64 {
        self.0
    }

    pub fn from_secs_f64(secs: f64) -> Result<Self, String> {
        if !secs.is_finite() {
            return Err("duration must be a finite number".to_string());
        }
        if secs < 0.0 {
            return Err(format!("duration must be non-negative, got {secs}"));
        }
        let micros = (secs * 1_000_000.0).round();
        if micros > u64::MAX as f64 {
            return Err(format!("duration overflow: {secs}"));
        }
        Ok(Self(micros as u64))
    }

    pub fn as_secs_f64(self) -> f64 {
        self.0 as f64 / 1_000_000.0
    }

    pub fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub fn saturating_add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }

    pub fn checked_add(self, other: Self) -> Option<Self> {
        self.0.checked_add(other.0).map(Self)
    }

    pub fn checked_sub(self, other: Self) -> Option<Self> {
        self.0.checked_sub(other.0).map(Self)
    }

    pub fn saturating_sub(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0))
    }

    /// Formats the duration as a compact decimal number of seconds for ffmpeg filters.
    pub fn to_ffmpeg_seconds(self) -> String {
        let secs = self.0 / 1_000_000;
        let rem = self.0 % 1_000_000;
        if rem == 0 {
            return secs.to_string();
        }
        let frac = format!("{rem:06}");
        let trimmed = frac.trim_end_matches('0');
        format!("{secs}.{trimmed}")
    }

    /// Formats as HH:MM:SS.mmm for user-facing summaries.
    pub fn to_human(self) -> String {
        let total_ms = self.0 / 1_000;
        let ms = total_ms % 1_000;
        let total_secs = total_ms / 1_000;
        let s = total_secs % 60;
        let total_mins = total_secs / 60;
        let m = total_mins % 60;
        let h = total_mins / 60;
        format!("{h:02}:{m:02}:{s:02}.{ms:03}")
    }
}

impl fmt::Display for DurationUs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_ffmpeg_seconds())
    }
}

impl FromStr for DurationUs {
    type Err = String;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let s = raw.trim();
        if s.is_empty() {
            return Err("duration string cannot be empty".to_string());
        }
        if s.starts_with('-') {
            return Err(format!("duration must be non-negative, got '{raw}'"));
        }

        if let Some(ms_str) = s.strip_suffix("ms") {
            let ms = ms_str
                .trim()
                .parse::<f64>()
                .map_err(|_| format!("invalid millisecond duration '{raw}'"))?;
            if !ms.is_finite() || ms < 0.0 {
                return Err(format!("invalid millisecond duration '{raw}'"));
            }
            return Self::from_secs_f64(ms / 1_000.0);
        }

        if let Some(sec_str) = s.strip_suffix('s') {
            let secs = sec_str
                .trim()
                .parse::<f64>()
                .map_err(|_| format!("invalid second duration '{raw}'"))?;
            return Self::from_secs_f64(secs);
        }

        if s.contains(':') {
            return parse_clock_format(s);
        }

        let secs = s
            .parse::<f64>()
            .map_err(|_| format!("invalid duration '{raw}' (expected seconds, '5s', '500ms', 'MM:SS.mmm', or 'HH:MM:SS.mmm')"))?;
        Self::from_secs_f64(secs)
    }
}

fn parse_clock_format(s: &str) -> Result<DurationUs, String> {
    let parts: Vec<&str> = s.split(':').collect();
    match parts.as_slice() {
        [mm_str, ss_str] => {
            let minutes = parse_strict_u64(mm_str, "minutes", s)?;
            let (secs, micros) = parse_seconds_and_micros(ss_str, s)?;
            let total_secs = minutes
                .checked_mul(60)
                .and_then(|v| v.checked_add(secs))
                .ok_or_else(|| format!("duration overflow in '{s}'"))?;
            combine_secs_micros(total_secs, micros, s)
        }
        [hh_str, mm_str, ss_str] => {
            let hours = parse_strict_u64(hh_str, "hours", s)?;
            let minutes = parse_strict_u64(mm_str, "minutes", s)?;
            if minutes >= 60 {
                return Err(format!(
                    "minutes component must be < 60 in duration '{s}', got {minutes}"
                ));
            }
            let (secs, micros) = parse_seconds_and_micros(ss_str, s)?;
            let total_secs = hours
                .checked_mul(3_600)
                .and_then(|v| v.checked_add(minutes.checked_mul(60)?))
                .and_then(|v| v.checked_add(secs))
                .ok_or_else(|| format!("duration overflow in '{s}'"))?;
            combine_secs_micros(total_secs, micros, s)
        }
        _ => Err(format!(
            "invalid clock duration '{s}' (expected 'MM:SS[.mmm]' or 'HH:MM:SS[.mmm]')"
        )),
    }
}

fn parse_strict_u64(part: &str, label: &str, full: &str) -> Result<u64, String> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid {label} in duration '{full}'"));
    }
    part.parse::<u64>()
        .map_err(|_| format!("invalid {label} in duration '{full}'"))
}

fn parse_seconds_and_micros(ss_str: &str, full: &str) -> Result<(u64, u64), String> {
    let (secs, micros) = match ss_str.split_once('.') {
        None => {
            let secs = parse_strict_u64(ss_str, "seconds", full)?;
            (secs, 0)
        }
        Some((int_part, frac_part)) => {
            let secs = parse_strict_u64(int_part, "seconds", full)?;
            if frac_part.is_empty() || !frac_part.bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!("invalid fractional seconds in duration '{full}'"));
            }
            let padded: String = frac_part
                .chars()
                .chain(std::iter::repeat('0'))
                .take(6)
                .collect();
            let mut micros = padded
                .parse::<u64>()
                .map_err(|_| format!("invalid fractional seconds in duration '{full}'"))?;
            // Round half-up using the 7th fractional digit if present.
            if let Some(ch) = frac_part.as_bytes().get(6)
                && *ch >= b'5'
            {
                micros += 1;
            }
            (secs, micros)
        }
    };
    // Validate the parsed integer seconds field before carrying rounding overflow.
    if secs >= 60 {
        return Err(format!(
            "seconds component must be < 60 in duration '{full}', got {secs}"
        ));
    }
    if micros >= 1_000_000 {
        Ok((secs + 1, micros - 1_000_000))
    } else {
        Ok((secs, micros))
    }
}

fn combine_secs_micros(total_secs: u64, micros: u64, full: &str) -> Result<DurationUs, String> {
    total_secs
        .checked_mul(1_000_000)
        .and_then(|v| v.checked_add(micros))
        .map(DurationUs)
        .ok_or_else(|| format!("duration overflow in '{full}'"))
}

impl<'de> Deserialize<'de> for DurationUs {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct DurationVisitor;

        impl<'de> de::Visitor<'de> for DurationVisitor {
            type Value = DurationUs;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a non-negative number of seconds or a duration string (e.g. '5s', '500ms', '01:23.5', '00:01:23.500')")
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if v < 0 {
                    return Err(E::custom(format!("duration must be non-negative, got {v}")));
                }
                DurationUs::from_secs_f64(v as f64).map_err(E::custom)
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                v.checked_mul(1_000_000)
                    .map(DurationUs)
                    .ok_or_else(|| E::custom(format!("duration overflow: {v}")))
            }

            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                DurationUs::from_secs_f64(v).map_err(E::custom)
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                v.parse::<DurationUs>().map_err(E::custom)
            }
        }

        deserializer.deserialize_any(DurationVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_various_formats() {
        assert_eq!("3".parse::<DurationUs>().unwrap().as_micros(), 3_000_000);
        assert_eq!("2.5".parse::<DurationUs>().unwrap().as_micros(), 2_500_000);
        assert_eq!("5.5s".parse::<DurationUs>().unwrap().as_micros(), 5_500_000);
        assert_eq!("500ms".parse::<DurationUs>().unwrap().as_micros(), 500_000);
        assert_eq!(
            "01:23.5".parse::<DurationUs>().unwrap().as_micros(),
            83_500_000
        );
        assert_eq!(
            "00:01:23.500".parse::<DurationUs>().unwrap().as_micros(),
            83_500_000
        );
        assert_eq!(
            "01:00:00".parse::<DurationUs>().unwrap().as_micros(),
            3_600_000_000
        );
        assert_eq!(
            "00:00:59.9999999".parse::<DurationUs>().unwrap().as_micros(),
            60_000_000
        );
    }

    #[test]
    fn reject_invalid_formats() {
        for bad in ["", "-1", "-1s", "01:60", "01:60:00", "abc", "1:2:3:4", "01:02."] {
            assert!(bad.parse::<DurationUs>().is_err(), "expected error for {bad:?}");
        }
    }

    #[test]
    fn format_ffmpeg_and_human() {
        assert_eq!(DurationUs::from_micros(3_000_000).to_ffmpeg_seconds(), "3");
        assert_eq!(DurationUs::from_micros(1_500_000).to_ffmpeg_seconds(), "1.5");
        assert_eq!(
            DurationUs::from_micros(123_450).to_ffmpeg_seconds(),
            "0.12345"
        );
        assert_eq!(
            DurationUs::from_micros(3_723_500_000).to_human(),
            "01:02:03.500"
        );
    }
}
