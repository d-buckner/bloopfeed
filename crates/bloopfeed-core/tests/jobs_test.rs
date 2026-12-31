use bloopfeed_core::jobs::{can_transition, retry_delay_secs, should_retry, JobStatus, RetryPolicy};

#[test]
fn job_status_active_and_terminal_flags() {
    assert!(JobStatus::Queued.is_active());
    assert!(JobStatus::Running.is_active());
    assert!(!JobStatus::Queued.is_terminal());
    assert!(JobStatus::Succeeded.is_terminal());
    assert!(JobStatus::Failed.is_terminal());
    assert!(JobStatus::Cancelled.is_terminal());
    assert!(!JobStatus::Failed.is_active());
}

#[test]
fn valid_transitions() {
    assert!(can_transition(JobStatus::Queued, JobStatus::Running));
    assert!(can_transition(JobStatus::Queued, JobStatus::Cancelled));
    assert!(can_transition(JobStatus::Running, JobStatus::Succeeded));
    assert!(can_transition(JobStatus::Running, JobStatus::Failed));
    assert!(can_transition(JobStatus::Running, JobStatus::Queued));
    assert!(can_transition(JobStatus::Running, JobStatus::Cancelled));
    assert!(can_transition(JobStatus::Failed, JobStatus::Queued));
    assert!(can_transition(JobStatus::Cancelled, JobStatus::Queued));
}

#[test]
fn invalid_transitions() {
    assert!(!can_transition(JobStatus::Queued, JobStatus::Succeeded));
    assert!(!can_transition(JobStatus::Succeeded, JobStatus::Running));
    assert!(!can_transition(JobStatus::Succeeded, JobStatus::Queued));
    assert!(!can_transition(JobStatus::Failed, JobStatus::Running));
    assert!(!can_transition(JobStatus::Cancelled, JobStatus::Running));
}

#[test]
fn retry_delay_grows_exponentially_and_caps() {
    let policy = RetryPolicy {
        max_attempts: 5,
        base_delay_secs: 30,
        max_delay_secs: 100,
    };
    assert_eq!(retry_delay_secs(1, &policy), 30);
    assert_eq!(retry_delay_secs(2, &policy), 60);
    assert_eq!(retry_delay_secs(3, &policy), 100);
    assert_eq!(retry_delay_secs(10, &policy), 100);
    assert_eq!(retry_delay_secs(0, &policy), 30);
}

#[test]
fn should_retry_until_max_attempts() {
    assert!(should_retry(1, 3));
    assert!(should_retry(2, 3));
    assert!(!should_retry(3, 3));
    assert!(!should_retry(1, 1));
}

#[test]
fn status_round_trips_through_strings() {
    for status in [
        JobStatus::Queued,
        JobStatus::Running,
        JobStatus::Succeeded,
        JobStatus::Failed,
        JobStatus::Cancelled,
    ] {
        assert_eq!(JobStatus::parse(status.as_str()), Some(status));
        assert_eq!(status.to_string(), status.as_str());
    }
    assert_eq!(JobStatus::parse("bogus"), None);
}
