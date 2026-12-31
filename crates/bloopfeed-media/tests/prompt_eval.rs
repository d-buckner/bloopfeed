use std::path::PathBuf;

use bloopfeed_core::config::ProcessingConfig;
use bloopfeed_core::detection::{predictions_to_ranges, MatchConfig};
use bloopfeed_core::prompt::{build_user_prompt, SYSTEM_PROMPT};
use bloopfeed_core::time::{plan_cuts, CutConfig, TimeRange};
use bloopfeed_core::transcript::{chunk_ranges, format_excerpt, Transcript};
use bloopfeed_media::classifier::OpenAiClassifier;
use serde::Deserialize;

const EDGE_TOLERANCE_SECS: f64 = 2.0;
const FALSE_POSITIVE_SLACK_SECS: f64 = 5.0;
const MIN_COVERAGE: f64 = 0.98;
const MAX_FALSE_POSITIVE_SECS: f64 = 3.0;

#[derive(Deserialize)]
struct Fixture {
    name: String,
    podcast_title: String,
    duration_secs: f64,
    expected_ad_ranges: Vec<TimeRange>,
    transcript: Transcript,
}

fn base_url() -> String {
    std::env::var("BLOOPFEED_LIVE_BASE_URL")
        .expect("BLOOPFEED_LIVE_BASE_URL must be set to an OpenAI-compatible base URL")
}

fn api_key() -> Option<String> {
    std::env::var("BLOOPFEED_LIVE_API_KEY")
        .ok()
        .or_else(|| std::env::var("OPENAI_API_KEY").ok())
        .filter(|k| !k.trim().is_empty())
}

fn llm_model() -> String {
    std::env::var("BLOOPFEED_LIVE_LLM_MODEL")
        .expect("BLOOPFEED_LIVE_LLM_MODEL must be set")
}

fn system_prompt() -> (String, String) {
    match std::env::var("BLOOPFEED_EVAL_PROMPT_FILE") {
        Ok(path) if !path.trim().is_empty() => {
            let prompt = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("could not read prompt file {path}: {e}"));
            (prompt, path)
        }
        _ => (SYSTEM_PROMPT.to_string(), "built-in".to_string()),
    }
}

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../evals")
}

fn load_fixtures(filter: Option<String>) -> Vec<(PathBuf, Fixture)> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(fixtures_dir())
        .expect("evals directory missing")
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .filter(|path| {
            filter
                .as_deref()
                .is_none_or(|needle| path.to_string_lossy().contains(needle))
        })
        .map(|path| {
            let raw = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("could not read {}: {e}", path.display()));
            let fixture: Fixture = serde_json::from_str(&raw)
                .unwrap_or_else(|e| panic!("invalid fixture {}: {e}", path.display()));
            (path, fixture)
        })
        .collect()
}

fn intersection_secs(a: TimeRange, b: TimeRange) -> f64 {
    ((a.end.min(b.end)) - (a.start.max(b.start))).max(0.0)
}

/// Fraction of the expected ad range covered by predicted cuts, ignoring a
/// small tolerance at each edge (fade and timestamp rounding).
fn coverage(expected: TimeRange, predicted: &[TimeRange]) -> f64 {
    let len = expected.duration();
    if len <= 0.0 {
        return 1.0;
    }
    let trim = EDGE_TOLERANCE_SECS.min(len / 2.0);
    let effective = TimeRange {
        start: expected.start + trim,
        end: expected.end - trim,
    };
    let covered: f64 = predicted.iter().map(|p| intersection_secs(effective, *p)).sum();
    covered / effective.duration()
}

fn false_positive_secs(expected: &[TimeRange], predicted: &[TimeRange], merge_gap_secs: f64) -> f64 {
    let mut allowed: Vec<TimeRange> = expected
        .iter()
        .map(|e| TimeRange {
            start: (e.start - FALSE_POSITIVE_SLACK_SECS).max(0.0),
            end: e.end + FALSE_POSITIVE_SLACK_SECS,
        })
        .collect();
    // plan_cuts merges ads separated by at most merge_gap_secs, so that gap is
    // not a prompt false positive.
    for pair in expected.windows(2) {
        if pair[1].start - pair[0].end <= merge_gap_secs {
            allowed.push(TimeRange {
                start: pair[0].end,
                end: pair[1].start,
            });
        }
    }
    predicted
        .iter()
        .map(|p| {
            let covered: f64 = allowed.iter().map(|a| intersection_secs(*p, *a)).sum();
            (p.duration() - covered).max(0.0)
        })
        .sum()
}

async fn run_fixture(fixture: &Fixture, system_prompt: &str) -> Result<(), String> {
    let processing = ProcessingConfig::default();
    let classifier = OpenAiClassifier::new(
        base_url(),
        api_key(),
        llm_model(),
        4096,
        300,
    )
    .map_err(|e| format!("classifier: {e}"))?;

    let chunks = chunk_ranges(
        fixture.transcript.segments.len(),
        processing.chunk_segments,
        processing.overlap_segments,
    )
    .map_err(|e| format!("chunks: {e}"))?;

    let mut detected: Vec<TimeRange> = Vec::new();
    for (index, chunk) in chunks.iter().enumerate() {
        let segments = &fixture.transcript.segments[chunk.start_seg..chunk.end_seg];
        let excerpt = format_excerpt(
            segments,
            chunk.start_seg == 0,
            chunk.end_seg == fixture.transcript.segments.len(),
        );
        let user_prompt = build_user_prompt(&fixture.podcast_title, &excerpt);
        let response = classifier
            .classify(index, system_prompt, &user_prompt)
            .await
            .map_err(|e| format!("chunk {index}: {e}"))?;
        let ranges = predictions_to_ranges(
            &response.ad_segments,
            segments,
            &MatchConfig {
                min_confidence: processing.min_confidence,
                tolerance_secs: 0.75,
            },
        );
        let first = segments.first().map(|s| s.start).unwrap_or(0.0);
        let last = segments.last().map(|s| s.end).unwrap_or(0.0);
        println!(
            "  chunk {index:02} [{first:.1}-{last:.1}] type={:?} conf={:?} preds={:?} ranges={:?}",
            response.content_type, response.confidence, response.ad_segments, ranges
        );
        detected.extend(ranges);
    }

    let plan = plan_cuts(
        fixture.duration_secs,
        &detected,
        &CutConfig {
            fade_ms: processing.fade_ms,
            min_ad_length_secs: processing.min_ad_length_secs,
            merge_gap_secs: processing.merge_gap_secs,
        },
    );

    let mut failures = Vec::new();
    println!("  cuts: {:?}", plan.ad_ranges);
    for expected in &fixture.expected_ad_ranges {
        let cov = coverage(*expected, &plan.ad_ranges);
        println!(
            "  expected [{:.2}-{:.2}] coverage={:.2}",
            expected.start, expected.end, cov
        );
        if cov < MIN_COVERAGE {
            failures.push(format!(
                "missed ad [{:.2}-{:.2}] coverage {:.2}",
                expected.start, expected.end, cov
            ));
        }
    }
    let fp = false_positive_secs(
        &fixture.expected_ad_ranges,
        &plan.ad_ranges,
        processing.merge_gap_secs,
    );
    println!("  false positive seconds: {fp:.2}");
    if fp > MAX_FALSE_POSITIVE_SECS {
        failures.push(format!("false positive seconds {fp:.2}"));
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

#[tokio::test]
#[ignore = "calls a live OpenAI-compatible endpoint"]
async fn live_prompt_eval_on_known_episodes() {
    let (prompt, label) = system_prompt();
    let filter = std::env::var("BLOOPFEED_EVAL_FILTER").ok();
    let fixtures = load_fixtures(filter);
    assert!(!fixtures.is_empty(), "no eval fixtures found");
    println!("prompt={label} model={}", llm_model());

    let mut failures = Vec::new();
    for (path, fixture) in &fixtures {
        println!("fixture {} ({})", fixture.name, path.display());
        if let Err(err) = run_fixture(fixture, &prompt).await {
            println!("  FAIL: {err}");
            failures.push(format!("{}: {err}", fixture.name));
        }
    }
    assert!(failures.is_empty(), "eval failures: {}", failures.join(" | "));
}

#[test]
fn fixture_files_are_valid() {
    for (_, fixture) in load_fixtures(None) {
        assert!(!fixture.transcript.segments.is_empty(), "{}", fixture.name);
        for range in &fixture.expected_ad_ranges {
            assert!(
                range.start >= 0.0
                    && range.end > range.start
                    && range.end <= fixture.duration_secs + EDGE_TOLERANCE_SECS,
                "{}: bad expected range {range:?}",
                fixture.name
            );
        }
    }
}
