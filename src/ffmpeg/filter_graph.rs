use crate::scenario::duration::DurationUs;
use crate::scenario::schema::FitMode;
use crate::timeline::model::{
    ResolvedClip, ResolvedClipSource, ResolvedOutput, ResolvedTimeline, ResolvedTransition,
    format_clean_f64,
};

#[derive(Debug)]
pub struct BuiltFilterGraph {
    pub script: String,
    pub video_label: String,
    pub audio_label: String,
}

struct Segment {
    video_label: String,
    audio_label: String,
    duration: DurationUs,
    transition_out: Option<ResolvedTransition>,
}

/// Builds the complete `filter_complex` graph from a resolved timeline.
/// `clip_input_indices[i]` is `Some(idx)` for `image`/`video` clips and `None` for `color`.
pub fn build_filter_graph(
    timeline: &ResolvedTimeline,
    clip_input_indices: &[Option<usize>],
    bgm_input_index: Option<usize>,
) -> BuiltFilterGraph {
    let mut lines = Vec::new();
    let out = &timeline.output;
    let sr = out.audio.sample_rate;
    let layout = out.audio.channel_layout();
    let fps = out.fps_string();

    // 1. Normalize every clip into [v{i}] and [a{i}] with matching format and exact duration.
    for (i, clip) in timeline.clips.iter().enumerate() {
        let v_label = format!("[v{i}]");
        let a_label = format!("[a{i}]");

        lines.push(build_clip_video_chain(
            clip,
            clip_input_indices[i],
            out,
            &fps,
            &v_label,
        ));
        lines.push(build_clip_audio_chain(
            clip,
            clip_input_indices[i],
            sr,
            layout,
            &a_label,
        ));
    }

    // 2. Group consecutive cut-joined clips into segments and concat within each segment.
    let mut segments: Vec<Segment> = Vec::new();
    let mut current_group: Vec<usize> = Vec::new();
    let mut current_dur = DurationUs::ZERO;

    for (i, clip) in timeline.clips.iter().enumerate() {
        current_group.push(i);
        current_dur = current_dur.saturating_add(clip.duration);

        let is_last = i + 1 == timeline.clips.len();
        if clip.transition_out.is_some() || is_last {
            let seg_idx = segments.len();
            let (seg_v, seg_a) = if current_group.len() == 1 {
                let k = current_group[0];
                (format!("[v{k}]"), format!("[a{k}]"))
            } else {
                let inputs: String = current_group
                    .iter()
                    .map(|k| format!("[v{k}][a{k}]"))
                    .collect();
                let sv = format!("[sv{seg_idx}]");
                let sa = format!("[sa{seg_idx}]");
                lines.push(format!(
                    "{inputs}concat=n={}:v=1:a=1{sv}{sa}",
                    current_group.len()
                ));
                (sv, sa)
            };

            segments.push(Segment {
                video_label: seg_v,
                audio_label: seg_a,
                duration: current_dur,
                transition_out: clip.transition_out.clone(),
            });

            current_group.clear();
            current_dur = DurationUs::ZERO;
        }
    }

    // 3. Join segments sequentially with xfade + acrossfade.
    let mut acc_v = segments[0].video_label.clone();
    let mut acc_a = segments[0].audio_label.clone();
    let mut acc_dur = segments[0].duration;

    for m in 0..(segments.len() - 1) {
        let trans = segments[m]
            .transition_out
            .as_ref()
            .expect("non-final segment must have transition_out");
        let next = &segments[m + 1];
        let offset = acc_dur.saturating_sub(trans.duration);

        let next_v = format!("[xv{m}]");
        let next_a = format!("[xa{m}]");

        lines.push(format!(
            "{acc_v}{}xfade=transition={}:duration={}:offset={}{next_v}",
            next.video_label,
            trans.kind.as_ffmpeg_str(),
            trans.duration.to_ffmpeg_seconds(),
            offset.to_ffmpeg_seconds(),
        ));
        lines.push(format!(
            "{acc_a}{}acrossfade=d={}:c1=tri:c2=tri{next_a}",
            next.audio_label,
            trans.duration.to_ffmpeg_seconds(),
        ));

        acc_v = next_v;
        acc_a = next_a;
        acc_dur = acc_dur
            .saturating_add(next.duration)
            .saturating_sub(trans.duration);
    }

    // 4. Mix optional BGM without automatic normalization attenuation.
    let final_audio = if let (Some(bgm), Some(bgm_idx)) = (&timeline.bgm, bgm_input_index) {
        let mut bgm_filters = vec![
            format!("atrim=duration={}", bgm.effective_duration.to_ffmpeg_seconds()),
            "asetpts=PTS-STARTPTS".to_string(),
            format!("aformat=sample_fmts=fltp:sample_rates={sr}:channel_layouts={layout}"),
            format!("volume={}", format_clean_f64(bgm.volume)),
        ];
        if !bgm.fade_in.is_zero() {
            bgm_filters.push(format!(
                "afade=t=in:st=0:d={}",
                bgm.fade_in.to_ffmpeg_seconds()
            ));
        }
        if !bgm.fade_out.is_zero() {
            let fade_out_start = bgm.effective_duration.saturating_sub(bgm.fade_out);
            bgm_filters.push(format!(
                "afade=t=out:st={}:d={}",
                fade_out_start.to_ffmpeg_seconds(),
                bgm.fade_out.to_ffmpeg_seconds()
            ));
        }
        lines.push(format!("[{bgm_idx}:a]{}[a_bgm]", bgm_filters.join(",")));
        lines.push(format!(
            "{acc_a}[a_bgm]amix=inputs=2:duration=first:dropout_transition=0:normalize=0[a_out]"
        ));
        "[a_out]".to_string()
    } else {
        acc_a
    };

    BuiltFilterGraph {
        script: lines.join(";\n"),
        video_label: acc_v,
        audio_label: final_audio,
    }
}

fn build_clip_video_chain(
    clip: &ResolvedClip,
    input_idx: Option<usize>,
    out: &ResolvedOutput,
    fps: &str,
    out_label: &str,
) -> String {
    let dur = clip.duration.to_ffmpeg_seconds();
    let w = out.width;
    let h = out.height;
    let pix_fmt = &out.video.pixel_format;

    let mut filters = Vec::new();
    let prefix = match &clip.source {
        ResolvedClipSource::Color { color_hex } => {
            filters.push(format!("color=c={color_hex}:s={w}x{h}:r={fps}:d={dur}"));
            filters.push("setsar=1".to_string());
            filters.push(format!("format={pix_fmt}"));
            filters.push(format!("trim=duration={dur}"));
            filters.push("setpts=PTS-STARTPTS".to_string());
            filters.push("settb=AVTB".to_string());
            String::new()
        }
        ResolvedClipSource::Image { .. } => {
            let idx = input_idx.expect("image clip must have an input index");
            push_fit_filters(&mut filters, clip.fit, w, h, &out.background_hex);
            filters.push("setsar=1".to_string());
            filters.push(format!("fps={fps}"));
            filters.push(format!("format={pix_fmt}"));
            filters.push(format!("trim=duration={dur}"));
            filters.push("setpts=PTS-STARTPTS".to_string());
            filters.push("settb=AVTB".to_string());
            format!("[{idx}:v]")
        }
        ResolvedClipSource::Video { .. } => {
            let idx = input_idx.expect("video clip must have an input index");
            push_fit_filters(&mut filters, clip.fit, w, h, &out.background_hex);
            filters.push("setsar=1".to_string());
            filters.push(format!("fps={fps}"));
            filters.push(format!("format={pix_fmt}"));
            // Clone the last frame briefly before trimming so VFR/EOF rounding never drops duration.
            filters.push("tpad=stop_mode=clone:stop_duration=1".to_string());
            filters.push(format!("trim=duration={dur}"));
            filters.push("setpts=PTS-STARTPTS".to_string());
            filters.push("settb=AVTB".to_string());
            format!("[{idx}:v]")
        }
    };

    if !clip.fade_in.is_zero() {
        filters.push(format!(
            "fade=t=in:st=0:d={}",
            clip.fade_in.to_ffmpeg_seconds()
        ));
    }
    if !clip.fade_out.is_zero() {
        let fade_out_start = clip.duration.saturating_sub(clip.fade_out);
        filters.push(format!(
            "fade=t=out:st={}:d={}",
            fade_out_start.to_ffmpeg_seconds(),
            clip.fade_out.to_ffmpeg_seconds()
        ));
    }

    format!("{prefix}{}{out_label}", filters.join(","))
}

fn push_fit_filters(filters: &mut Vec<String>, fit: FitMode, w: u32, h: u32, bg_hex: &str) {
    match fit {
        FitMode::Contain => {
            filters.push(format!(
                "scale={w}:{h}:force_original_aspect_ratio=decrease"
            ));
            filters.push(format!(
                "pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color={bg_hex}"
            ));
        }
        FitMode::Cover => {
            filters.push(format!(
                "scale={w}:{h}:force_original_aspect_ratio=increase"
            ));
            filters.push(format!("crop={w}:{h}"));
        }
        FitMode::Stretch => {
            filters.push(format!("scale={w}:{h}"));
        }
    }
}

fn build_clip_audio_chain(
    clip: &ResolvedClip,
    input_idx: Option<usize>,
    sr: u32,
    layout: &str,
    out_label: &str,
) -> String {
    let dur = clip.duration.to_ffmpeg_seconds();
    let mut filters = Vec::new();
    let prefix = match &clip.source {
        ResolvedClipSource::Video {
            has_audio: true,
            volume,
            ..
        } => {
            let idx = input_idx.expect("video clip must have an input index");
            filters.push(format!("atrim=duration={dur}"));
            filters.push("asetpts=PTS-STARTPTS".to_string());
            filters.push(format!("volume={}", format_clean_f64(*volume)));
            filters.push(format!(
                "aformat=sample_fmts=fltp:sample_rates={sr}:channel_layouts={layout}"
            ));
            filters.push(format!("apad=whole_dur={dur}"));
            filters.push(format!("atrim=0:{dur}"));
            filters.push("asetpts=PTS-STARTPTS".to_string());
            format!("[{idx}:a]")
        }
        _ => {
            filters.push(format!(
                "anullsrc=channel_layout={layout}:sample_rate={sr}"
            ));
            filters.push(format!("atrim=0:{dur}"));
            filters.push("asetpts=PTS-STARTPTS".to_string());
            String::new()
        }
    };

    if !clip.fade_in.is_zero() {
        filters.push(format!(
            "afade=t=in:st=0:d={}",
            clip.fade_in.to_ffmpeg_seconds()
        ));
    }
    if !clip.fade_out.is_zero() {
        let fade_out_start = clip.duration.saturating_sub(clip.fade_out);
        filters.push(format!(
            "afade=t=out:st={}:d={}",
            fade_out_start.to_ffmpeg_seconds(),
            clip.fade_out.to_ffmpeg_seconds()
        ));
    }

    format!("{prefix}{}{out_label}", filters.join(","))
}
