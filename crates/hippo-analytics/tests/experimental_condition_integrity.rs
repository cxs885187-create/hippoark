use hippo_analytics::{AnalyticsInput, AnalyticsObservationKind, analyze};

#[test]
fn feedback_events_do_not_count_as_observed_language_progress() {
    let input = AnalyticsInput::synthetic()
        .with_feedback_event("讲得真清楚")
        .with_approved_segment("segment-1", "年轻时我跟师傅学织网")
        .with_agent_prompt("segment-2", "您还记得当时的工具吗？")
        .with_unapproved_segment("segment-3", "还在整理里");

    let result = analyze(input).unwrap();

    assert_eq!(result.source_segment_ids, vec!["segment-1"]);
    assert_eq!(result.feedback_event_count_in_metrics, 0);
    assert_eq!(
        result
            .observations
            .iter()
            .map(|o| &o.kind)
            .collect::<Vec<_>>(),
        vec![&AnalyticsObservationKind::ApprovedSegment]
    );
}

#[test]
fn low_quality_samples_do_not_enter_personal_baseline() {
    let input = AnalyticsInput::synthetic()
        .with_approved_segment("segment-1", "年轻时我跟师傅学织网")
        .with_sample_quality("segment-1", 0.41)
        .with_approved_segment("segment-2", "后来我就慢慢学会了")
        .with_sample_quality("segment-2", 0.92);

    let result = analyze(input).unwrap();

    assert_eq!(result.baseline_segments, vec!["segment-2"]);
    assert_eq!(result.comparison_label, "本次与个人基线相比");
    assert!(result.population_threshold.is_none());
}
