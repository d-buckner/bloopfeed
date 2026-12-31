use bloopfeed_core::time::{merge_ad_ranges, plan_cuts, CutConfig, TimeRange};

fn range(start: f64, end: f64) -> TimeRange {
    TimeRange::new(start, end).expect("valid range")
}

fn approx(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "expected {b}, got {a}");
}

fn config() -> CutConfig {
    CutConfig {
        fade_ms: 3000,
        min_ad_length_secs: 14.0,
        merge_gap_secs: 60.0,
    }
}

#[test]
fn time_range_rejects_invalid_values() {
    assert!(TimeRange::new(10.0, 5.0).is_err());
    assert!(TimeRange::new(-1.0, 5.0).is_err());
    assert!(TimeRange::new(0.0, f64::NAN).is_err());
    assert!(TimeRange::new(0.0, f64::INFINITY).is_err());
    let r = range(1.0, 4.0);
    approx(r.duration(), 3.0);
}

#[test]
fn merge_combines_overlapping_and_close_ranges() {
    let ranges = vec![range(0.0, 10.0), range(5.0, 15.0), range(70.0, 80.0)];
    let merged = merge_ad_ranges(&ranges, 1000.0, 60.0, 1.0);
    assert_eq!(merged.len(), 1);
    approx(merged[0].start, 0.0);
    approx(merged[0].end, 80.0);
}

#[test]
fn merge_keeps_separated_ranges() {
    let ranges = vec![range(10.0, 20.0), range(100.0, 110.0)];
    let merged = merge_ad_ranges(&ranges, 1000.0, 60.0, 1.0);
    assert_eq!(merged.len(), 2);
    approx(merged[0].start, 10.0);
    approx(merged[0].end, 20.0);
    approx(merged[1].start, 100.0);
    approx(merged[1].end, 110.0);
}

#[test]
fn merge_clamps_to_duration_and_drops_invalid() {
    let ranges = vec![
        range(90.0, 150.0),
        TimeRange {
            start: 20.0,
            end: 20.0,
        },
        TimeRange {
            start: 30.0,
            end: 25.0,
        },
    ];
    let merged = merge_ad_ranges(&ranges, 100.0, 60.0, 1.0);
    assert_eq!(merged.len(), 1);
    approx(merged[0].start, 90.0);
    approx(merged[0].end, 100.0);
}

#[test]
fn merge_extends_trailing_ad_to_episode_end() {
    let ranges = vec![range(10.0, 30.0), range(900.0, 950.0)];
    let merged = merge_ad_ranges(&ranges, 1000.0, 60.0, 1.0);
    assert_eq!(merged.len(), 2);
    approx(merged[1].start, 900.0);
    approx(merged[1].end, 1000.0);
}

#[test]
fn merge_drops_ads_shorter_than_minimum_after_merging() {
    let ranges = vec![range(10.0, 15.0), range(200.0, 230.0)];
    let merged = merge_ad_ranges(&ranges, 1000.0, 60.0, 14.0);
    assert_eq!(merged.len(), 1);
    approx(merged[0].start, 200.0);
    approx(merged[0].end, 230.0);
}

#[test]
fn plan_cuts_returns_full_episode_when_no_ads() {
    let plan = plan_cuts(300.0, &[], &config());
    assert!(plan.ad_ranges.is_empty());
    assert_eq!(plan.keep_ranges.len(), 1);
    approx(plan.keep_ranges[0].start, 0.0);
    approx(plan.keep_ranges[0].end, 300.0);
    assert_eq!(plan.fade_ms, 3000);
}

#[test]
fn plan_cuts_splits_keep_ranges_around_ads() {
    let ads = vec![range(30.0, 60.0), range(200.0, 230.0)];
    let plan = plan_cuts(400.0, &ads, &config());
    assert_eq!(plan.ad_ranges.len(), 2);
    assert_eq!(plan.keep_ranges.len(), 3);
    approx(plan.keep_ranges[0].start, 0.0);
    approx(plan.keep_ranges[0].end, 30.0);
    approx(plan.keep_ranges[1].start, 60.0);
    approx(plan.keep_ranges[1].end, 200.0);
    approx(plan.keep_ranges[2].start, 230.0);
    approx(plan.keep_ranges[2].end, 400.0);
}

#[test]
fn plan_cuts_returns_no_keep_ranges_when_ads_cover_episode() {
    let ads = vec![range(0.0, 200.0)];
    let plan = plan_cuts(200.0, &ads, &config());
    assert_eq!(plan.ad_ranges.len(), 1);
    assert!(plan.keep_ranges.is_empty());
}

#[test]
fn plan_cuts_ignores_zero_duration_episode() {
    let plan = plan_cuts(0.0, &[range(0.0, 10.0)], &config());
    assert!(plan.ad_ranges.is_empty());
    assert!(plan.keep_ranges.is_empty());
}
