use hippo_assets::{
    AssetClaim, AssetError, AssetReviewState, AssetStreamStatus, EvidenceLevel, SourceSpan,
    TurnAcceptedForMemory, process_asset_and_analysis_jobs,
};

#[test]
fn fact_claim_requires_at_least_one_source_span() {
    let claim = AssetClaim::fact("她年轻时学习织网", Vec::new());

    assert!(matches!(claim.validate(), Err(AssetError::MissingEvidence)));
}

#[test]
fn attribution_claim_is_marked_as_model_interpretation_and_requires_review() {
    let claim = AssetClaim::attribution(
        "她可能更喜欢从具体手艺经历讲起",
        vec![SourceSpan::synthetic("segment-1", 78, 94)],
    );

    assert_eq!(claim.evidence_level(), EvidenceLevel::ModelInterpretation);
    assert_eq!(claim.review_state(), AssetReviewState::NeedsHumanReview);
    assert!(claim.validate().is_ok());
}

#[test]
fn wisdom_claim_preserves_original_quote_and_audio_time_range() {
    let source = SourceSpan::synthetic("segment-1", 78, 94);
    let claim = AssetClaim::wisdom_quote("慢慢织，线才不会乱。", source.clone());

    assert_eq!(claim.original_quote(), Some("慢慢织，线才不会乱。"));
    assert_eq!(claim.source_spans(), &[source]);
    assert_eq!(claim.validate(), Ok(()));
}

#[test]
fn persona_claim_cannot_be_promoted_into_unsourced_fact() {
    let claim = AssetClaim::fact_from_persona("偏好慢节奏交流", "claim-slow-pace");

    assert_eq!(
        claim.validate(),
        Err(AssetError::PersonaClaimCannotCreateFact)
    );
}

#[test]
fn asset_failure_does_not_block_independent_language_analysis_job() {
    let event = TurnAcceptedForMemory::synthetic(
        "turn-1",
        vec![SourceSpan::synthetic("segment-1", 78, 94)],
    );
    let report = process_asset_and_analysis_jobs(
        event,
        AssetStreamStatus::failed("asset-job-1", "missing reviewed family approval"),
        AssetStreamStatus::succeeded("analysis-job-1"),
    );

    assert_eq!(report.asset.job_id(), "asset-job-1");
    assert_eq!(report.analysis.job_id(), "analysis-job-1");
    assert!(report.asset.is_failed());
    assert!(report.analysis.is_succeeded());
    assert!(report.asset.can_retry_independently());
}
