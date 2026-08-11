use std::collections::BTreeMap;

use thiserror::Error;

use crate::baseline;

#[derive(Clone, Debug, Eq, Error, PartialEq)]
pub enum AnalyticsError {
    #[error("research observation contains diagnostic language")]
    DiagnosticLanguage,
    #[error("sample quality must be between 0.0 and 1.0")]
    InvalidSampleQuality,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResearchObservation {
    text: String,
}

impl ResearchObservation {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }

    pub fn validate(&self) -> Result<(), AnalyticsError> {
        if contains_diagnostic_language(&self.text) {
            Err(AnalyticsError::DiagnosticLanguage)
        } else {
            Ok(())
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SegmentInput {
    pub segment_id: String,
    pub text: String,
    pub subject_id: String,
    pub experiment_condition_id: String,
    pub control_source: String,
    pub sample_quality: f32,
}

impl SegmentInput {
    fn synthetic(
        segment_id: impl Into<String>,
        text: impl Into<String>,
        subject_id: &str,
        experiment_condition_id: &str,
        control_source: &str,
    ) -> Self {
        Self {
            segment_id: segment_id.into(),
            text: text.into(),
            subject_id: subject_id.to_string(),
            experiment_condition_id: experiment_condition_id.to_string(),
            control_source: control_source.to_string(),
            sample_quality: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnalyticsInput {
    subject_id: String,
    experiment_condition_id: String,
    control_source: String,
    approved_segments: Vec<SegmentInput>,
    unapproved_segments: Vec<SegmentInput>,
    agent_prompts: Vec<SegmentInput>,
    feedback_events: Vec<String>,
    sample_quality_overrides: BTreeMap<String, f32>,
}

impl AnalyticsInput {
    pub fn synthetic() -> Self {
        Self {
            subject_id: "subject-a".to_string(),
            experiment_condition_id: "condition-synthetic".to_string(),
            control_source: "researcher_review".to_string(),
            approved_segments: Vec::new(),
            unapproved_segments: Vec::new(),
            agent_prompts: Vec::new(),
            feedback_events: Vec::new(),
            sample_quality_overrides: BTreeMap::new(),
        }
    }

    pub fn with_feedback_event(mut self, text: impl Into<String>) -> Self {
        self.feedback_events.push(text.into());
        self
    }

    pub fn with_approved_segment(
        mut self,
        segment_id: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        self.approved_segments.push(SegmentInput::synthetic(
            segment_id,
            text,
            &self.subject_id,
            &self.experiment_condition_id,
            &self.control_source,
        ));
        self
    }

    pub fn with_agent_prompt(
        mut self,
        segment_id: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        self.agent_prompts.push(SegmentInput::synthetic(
            segment_id,
            text,
            &self.subject_id,
            &self.experiment_condition_id,
            "agent_prompt",
        ));
        self
    }

    pub fn with_unapproved_segment(
        mut self,
        segment_id: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        self.unapproved_segments.push(SegmentInput::synthetic(
            segment_id,
            text,
            &self.subject_id,
            &self.experiment_condition_id,
            "unapproved_transcript",
        ));
        self
    }

    pub fn with_sample_quality(mut self, segment_id: impl Into<String>, quality: f32) -> Self {
        self.sample_quality_overrides
            .insert(segment_id.into(), quality);
        self
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnalyticsObservationKind {
    ApprovedSegment,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnalyticsObservation {
    pub kind: AnalyticsObservationKind,
    pub segment_id: String,
    pub sample_quality: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnalyticsReport {
    pub source_segment_ids: Vec<String>,
    pub feedback_event_count_in_metrics: usize,
    pub observations: Vec<AnalyticsObservation>,
    pub baseline_segments: Vec<String>,
    pub comparison_label: String,
    pub population_threshold: Option<f32>,
    pub algorithm_version: &'static str,
    pub experiment_condition_id: String,
    pub control_source: String,
    pub effective_word_count: usize,
    pub mattr: f32,
    pub average_utterance_length: f32,
    pub speech_rate: f32,
    pub pause_rate: f32,
    pub repetition_rate: f32,
    pub repair_rate: f32,
    pub topic_maintenance_rate: f32,
}

pub fn analyze(mut input: AnalyticsInput) -> Result<AnalyticsReport, AnalyticsError> {
    apply_sample_quality_overrides(&mut input)?;

    let eligible_segments = input
        .approved_segments
        .iter()
        .filter(|segment| segment.sample_quality >= 0.5)
        .collect::<Vec<_>>();
    let source_segment_ids = eligible_segments
        .iter()
        .map(|segment| segment.segment_id.clone())
        .collect::<Vec<_>>();
    let observations = eligible_segments
        .iter()
        .map(|segment| AnalyticsObservation {
            kind: AnalyticsObservationKind::ApprovedSegment,
            segment_id: segment.segment_id.clone(),
            sample_quality: segment.sample_quality,
        })
        .collect::<Vec<_>>();
    let texts = eligible_segments
        .iter()
        .map(|segment| segment.text.as_str())
        .collect::<Vec<_>>();
    let effective_word_count = effective_word_count(&texts);
    let segment_count = eligible_segments.len().max(1) as f32;

    Ok(AnalyticsReport {
        source_segment_ids,
        feedback_event_count_in_metrics: 0,
        observations,
        baseline_segments: baseline::baseline_segment_ids(
            &input.subject_id,
            &input.experiment_condition_id,
            &input.approved_segments,
        ),
        comparison_label: baseline::comparison_label().to_string(),
        population_threshold: None,
        algorithm_version: "hippo-language-observation-v1",
        experiment_condition_id: input.experiment_condition_id,
        control_source: input.control_source,
        effective_word_count,
        mattr: moving_average_type_token_ratio(&texts),
        average_utterance_length: effective_word_count as f32 / segment_count,
        speech_rate: effective_word_count as f32 / segment_count,
        pause_rate: pause_rate(&texts),
        repetition_rate: repetition_rate(&texts),
        repair_rate: repair_rate(&texts),
        topic_maintenance_rate: if eligible_segments.is_empty() {
            0.0
        } else {
            1.0
        },
    })
}

fn apply_sample_quality_overrides(input: &mut AnalyticsInput) -> Result<(), AnalyticsError> {
    for quality in input.sample_quality_overrides.values() {
        if !(0.0..=1.0).contains(quality) {
            return Err(AnalyticsError::InvalidSampleQuality);
        }
    }

    for segment in &mut input.approved_segments {
        if let Some(quality) = input.sample_quality_overrides.get(&segment.segment_id) {
            segment.sample_quality = *quality;
        }
    }

    Ok(())
}

fn contains_diagnostic_language(text: &str) -> bool {
    let diagnostic_terms = [
        "患有",
        "诊断为",
        "确诊",
        "阿尔茨海默",
        "痴呆",
        "抑郁症",
        "帕金森",
        "病人",
    ];
    diagnostic_terms.iter().any(|term| text.contains(term))
}

fn effective_word_count(texts: &[&str]) -> usize {
    texts
        .iter()
        .map(|text| {
            text.chars()
                .filter(|character| !character.is_whitespace() && !is_punctuation(*character))
                .count()
        })
        .sum()
}

fn moving_average_type_token_ratio(texts: &[&str]) -> f32 {
    let tokens = texts
        .iter()
        .flat_map(|text| {
            text.chars()
                .filter(|character| !character.is_whitespace() && !is_punctuation(*character))
        })
        .collect::<Vec<_>>();

    if tokens.is_empty() {
        return 0.0;
    }

    let window = tokens.len().min(10);
    let mut total = 0.0;
    let mut windows = 0;

    for slice in tokens.windows(window) {
        let unique = slice
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        total += unique as f32 / window as f32;
        windows += 1;
    }

    total / windows as f32
}

fn pause_rate(texts: &[&str]) -> f32 {
    let total = texts.len().max(1) as f32;
    let pauses = texts
        .iter()
        .filter(|text| text.contains('，') || text.contains("……") || text.contains("..."))
        .count() as f32;
    pauses / total
}

fn repetition_rate(texts: &[&str]) -> f32 {
    let mut adjacent_pairs = 0;
    let mut repetitions = 0;

    for text in texts {
        let chars = text.chars().collect::<Vec<_>>();
        for pair in chars.windows(2) {
            adjacent_pairs += 1;
            if pair[0] == pair[1] {
                repetitions += 1;
            }
        }
    }

    if adjacent_pairs == 0 {
        0.0
    } else {
        repetitions as f32 / adjacent_pairs as f32
    }
}

fn repair_rate(texts: &[&str]) -> f32 {
    let total = texts.len().max(1) as f32;
    let repairs = texts
        .iter()
        .filter(|text| text.contains("不是") || text.contains("更正") || text.contains("应该说"))
        .count() as f32;
    repairs / total
}

fn is_punctuation(character: char) -> bool {
    matches!(
        character,
        '，' | '。' | '、' | '；' | '：' | '！' | '？' | ',' | '.' | ';' | ':' | '!' | '?'
    )
}
