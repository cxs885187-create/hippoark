use hippo_analytics::{AnalyticsError, ResearchObservation};

#[test]
fn research_observation_rejects_diagnostic_language() {
    let observation = ResearchObservation::new("该受试者患有阿尔茨海默病");

    assert!(matches!(
        observation.validate(),
        Err(AnalyticsError::DiagnosticLanguage)
    ));
}

#[test]
fn research_observation_allows_non_diagnostic_language() {
    let observation = ResearchObservation::new("本次样本中停顿较长，建议复核录音质量");

    assert!(observation.validate().is_ok());
}
