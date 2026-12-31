use std::path::Path;
use std::process::Stdio;

use bloopfeed_core::time::TimeRange;
use bloopfeed_core::progress::{PipelineStage, ProgressReporter, StageProgress};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::MediaError;

fn secs(value: f64) -> String {
    format!("{value:.3}")
}

/// Build the ffmpeg arguments for cutting `keep_ranges` out of `source`.
/// Returns an empty vector when `keep_ranges` is empty; `cut_audio` rejects
/// that case before it runs ffmpeg.
pub fn build_cut_args(
    source: &Path,
    output: &Path,
    keep_ranges: &[TimeRange],
    fade_ms: u32,
    total_duration_secs: f64,
) -> Vec<String> {
    if keep_ranges.is_empty() {
        return Vec::new();
    }

    let mut chains: Vec<String> = Vec::with_capacity(keep_ranges.len());
    let mut labels = String::new();
    for (index, range) in keep_ranges.iter().enumerate() {
        let duration = range.duration();
        let mut chain = format!(
            "[0:a]atrim=start={}:end={},asetpts=PTS-STARTPTS",
            secs(range.start),
            secs(range.end)
        );
        if fade_ms > 0 && duration > 0.0 {
            let fade = (fade_ms as f64 / 1000.0).min(duration / 2.0);
            let at_episode_start = range.start <= 1e-9;
            let at_episode_end = total_duration_secs.is_finite()
                && total_duration_secs > 0.0
                && range.end >= total_duration_secs - 1e-9;
            if !at_episode_start {
                chain.push_str(&format!(",afade=t=in:st={}:d={}", secs(0.0), secs(fade)));
            }
            if !at_episode_end {
                chain.push_str(&format!(
                    ",afade=t=out:st={}:d={}",
                    secs(duration - fade),
                    secs(fade)
                ));
            }
        }
        chain.push_str(&format!("[a{index}]"));
        chains.push(chain);
        labels.push_str(&format!("[a{index}]"));
    }
    let count = keep_ranges.len();
    let filter = format!(
        "{};{labels}concat=n={count}:v=0:a=1[outa]",
        chains.join(";")
    );

    vec![
        "-y".to_string(),
        "-i".to_string(),
        source.display().to_string(),
        "-filter_complex".to_string(),
        filter,
        "-map".to_string(),
        "[outa]".to_string(),
        "-c:a".to_string(),
        "libmp3lame".to_string(),
        "-q:a".to_string(),
        "2".to_string(),
        output.display().to_string(),
    ]
}

pub async fn probe_duration_secs(path: &Path) -> Result<f64, MediaError> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(path)
        .output()
        .await
        .map_err(|e| MediaError::Io(format!("could not run ffprobe: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(MediaError::Process(format!(
            "ffprobe failed: {}",
            stderr.trim()
        )));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .trim()
        .parse::<f64>()
        .map_err(|e| MediaError::Parse(format!("invalid ffprobe duration '{stdout}': {e}")))
}

pub async fn cut_audio(
    source: &Path,
    output: &Path,
    keep_ranges: &[TimeRange],
    fade_ms: u32,
    total_duration_secs: f64,
) -> Result<f64, MediaError> {
    cut_audio_with_progress(
        source,
        output,
        keep_ranges,
        fade_ms,
        total_duration_secs,
        None,
    )
    .await
}

pub async fn cut_audio_with_progress(
    source: &Path,
    output: &Path,
    keep_ranges: &[TimeRange],
    fade_ms: u32,
    total_duration_secs: f64,
    progress: Option<&dyn ProgressReporter>,
) -> Result<f64, MediaError> {
    if keep_ranges.is_empty() {
        return Err(MediaError::Process("no keep ranges to cut".to_string()));
    }

    let mut args = build_cut_args(source, output, keep_ranges, fade_ms, total_duration_secs);
    if progress.is_some() {
        args.splice(
            1..1,
            [
                "-progress".to_string(),
                "pipe:1".to_string(),
                "-nostats".to_string(),
            ],
        );
    }
    let mut child = Command::new("ffmpeg")
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| MediaError::Io(format!("could not run ffmpeg: {e}")))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| MediaError::Process("ffmpeg stdout not captured".to_string()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| MediaError::Process("ffmpeg stderr not captured".to_string()))?;
    let stderr_task = tokio::spawn(async move {
        let mut reader = BufReader::new(stderr);
        let mut text = String::new();
        let _ = tokio::io::AsyncReadExt::read_to_string(&mut reader, &mut text).await;
        text
    });

    let expected_secs: f64 = keep_ranges.iter().map(TimeRange::duration).sum();
    let mut lines = BufReader::new(stdout).lines();
    while let Some(line) = lines
        .next_line()
        .await
        .map_err(|e| MediaError::Io(format!("could not read ffmpeg progress: {e}")))?
    {
        let value = line
            .strip_prefix("out_time_us=")
            .or_else(|| line.strip_prefix("out_time_ms="));
        if let (Some(value), Some(reporter), Some(_)) = (value, progress, Some(expected_secs)) {
            if let Ok(micros) = value.trim().parse::<i64>() {
                if micros >= 0 && expected_secs > 0.0 {
                    let fraction = (micros as f64 / 1_000_000.0) / expected_secs;
                    reporter
                        .report(StageProgress::new(PipelineStage::Cut, fraction))
                        .await;
                }
            }
        }
    }
    let status = child
        .wait()
        .await
        .map_err(|e| MediaError::Io(format!("could not wait for ffmpeg: {e}")))?;
    let stderr = stderr_task.await.unwrap_or_default();

    if !status.success() {
        return Err(MediaError::Process(format!(
            "ffmpeg cut failed: {}",
            stderr.trim()
        )));
    }

    probe_duration_secs(output).await
}
