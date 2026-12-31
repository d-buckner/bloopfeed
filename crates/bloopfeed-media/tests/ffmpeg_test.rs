use bloopfeed_core::time::TimeRange;
use bloopfeed_media::ffmpeg::{build_cut_args, cut_audio, probe_duration_secs};
use bloopfeed_media::MediaError;
use std::path::Path;
use std::process::Command;

fn range(start: f64, end: f64) -> TimeRange {
    TimeRange { start, end }
}

fn arg_after<'a>(args: &'a [String], key: &str) -> &'a str {
    args.iter()
        .position(|a| a == key)
        .map(|i| args[i + 1].as_str())
        .unwrap_or_else(|| panic!("missing {key} in {args:?}"))
}

#[test]
fn builds_atrim_concat_and_mp3_args_without_fades() {
    let args = build_cut_args(
        Path::new("/tmp/source.mp3"),
        Path::new("/tmp/output.mp3"),
        &[range(0.0, 4.0), range(6.0, 10.0)],
        0,
        10.0,
    );

    assert_eq!(args[0], "-y");
    assert_eq!(arg_after(&args, "-i"), "/tmp/source.mp3");
    assert_eq!(
        arg_after(&args, "-filter_complex"),
        "[0:a]atrim=start=0.000:end=4.000,asetpts=PTS-STARTPTS[a0];\
[0:a]atrim=start=6.000:end=10.000,asetpts=PTS-STARTPTS[a1];\
[a0][a1]concat=n=2:v=0:a=1[outa]"
    );
    assert_eq!(arg_after(&args, "-map"), "[outa]");
    assert_eq!(arg_after(&args, "-c:a"), "libmp3lame");
    assert_eq!(arg_after(&args, "-q:a"), "2");
    assert_eq!(args.last().unwrap(), "/tmp/output.mp3");
}

#[test]
fn applies_fades_only_at_cut_edges() {
    let args = build_cut_args(
        Path::new("/tmp/source.mp3"),
        Path::new("/tmp/output.mp3"),
        &[range(0.0, 4.0), range(6.0, 10.0)],
        1000,
        10.0,
    );

    assert_eq!(
        arg_after(&args, "-filter_complex"),
        "[0:a]atrim=start=0.000:end=4.000,asetpts=PTS-STARTPTS,afade=t=out:st=3.000:d=1.000[a0];\
[0:a]atrim=start=6.000:end=10.000,asetpts=PTS-STARTPTS,afade=t=in:st=0.000:d=1.000[a1];\
[a0][a1]concat=n=2:v=0:a=1[outa]"
    );
}

#[test]
fn clamps_fade_to_half_keep_range() {
    let args = build_cut_args(
        Path::new("/tmp/source.mp3"),
        Path::new("/tmp/output.mp3"),
        &[range(2.0, 3.0), range(12.0, 16.0)],
        1000,
        20.0,
    );

    assert_eq!(
        arg_after(&args, "-filter_complex"),
        "[0:a]atrim=start=2.000:end=3.000,asetpts=PTS-STARTPTS,\
afade=t=in:st=0.000:d=0.500,afade=t=out:st=0.500:d=0.500[a0];\
[0:a]atrim=start=12.000:end=16.000,asetpts=PTS-STARTPTS,\
afade=t=in:st=0.000:d=1.000,afade=t=out:st=3.000:d=1.000[a1];\
[a0][a1]concat=n=2:v=0:a=1[outa]"
    );
}

#[test]
fn empty_ranges_build_no_args() {
    let args = build_cut_args(
        Path::new("/tmp/source.mp3"),
        Path::new("/tmp/output.mp3"),
        &[],
        50,
        10.0,
    );
    assert!(args.is_empty());
}

#[tokio::test]
async fn empty_ranges_cut_is_an_error() {
    let result = cut_audio(
        Path::new("/tmp/does-not-exist.mp3"),
        Path::new("/tmp/out.mp3"),
        &[],
        50,
        10.0,
    )
    .await;
    assert!(matches!(result, Err(MediaError::Process(_))));
}

fn ffmpeg_available() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[tokio::test]
async fn cuts_out_middle_range_from_sine_mp3() {
    if !ffmpeg_available() {
        eprintln!("skipping: ffmpeg not available");
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("sine.mp3");
    let output = dir.path().join("cut.mp3");

    let status = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=10",
            "-c:a",
            "libmp3lame",
            "-q:a",
            "9",
        ])
        .arg(&source)
        .status()
        .unwrap();
    assert!(status.success(), "failed to synthesize sine");

    let total = probe_duration_secs(&source).await.unwrap();
    assert!((total - 10.0).abs() < 1.0, "unexpected source duration {total}");

    let duration = cut_audio(
        &source,
        &output,
        &[range(0.0, 4.0), range(6.0, total)],
        100,
        total,
    )
    .await
    .unwrap();
    assert!(output.exists());
    assert!((duration - 8.0).abs() < 0.5, "unexpected cut duration {duration}");
}
