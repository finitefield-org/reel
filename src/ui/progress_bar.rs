use indicatif::{ProgressBar, ProgressStyle};

use crate::scenario::duration::DurationUs;

pub struct RenderProgressBar {
    bar: ProgressBar,
    total_human: String,
}

impl RenderProgressBar {
    pub fn new(total: DurationUs) -> Self {
        let bar = ProgressBar::new(total.as_micros().max(1));
        let style = ProgressStyle::with_template(
            "{spinner:.green} [{elapsed_precise}] [{bar:32.cyan/blue}] {percent:>3}% {msg}",
        )
        .unwrap_or_else(|_| ProgressStyle::default_bar())
        .progress_chars("=>-");
        bar.set_style(style);
        let total_human = total.to_human();
        bar.set_message(format!("00:00:00.000 / {total_human}"));
        Self { bar, total_human }
    }

    pub fn update(&self, current_us: u64, speed: Option<&str>) {
        self.bar.set_position(current_us);
        let cur = DurationUs::from_micros(current_us).to_human();
        match speed {
            Some(spd) => self
                .bar
                .set_message(format!("{cur} / {} ({spd})", self.total_human)),
            None => self
                .bar
                .set_message(format!("{cur} / {}", self.total_human)),
        }
    }

    pub fn finish(&self) {
        self.bar.finish_with_message(format!(
            "{} / {} (done)",
            self.total_human, self.total_human
        ));
    }

    pub fn abandon(&self) {
        self.bar.abandon();
    }
}
