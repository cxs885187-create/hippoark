use crate::features::SegmentInput;

pub const PERSONAL_BASELINE_MIN_QUALITY: f32 = 0.75;

#[derive(Clone, Debug, PartialEq)]
pub struct PersonalBaselineSegment {
    pub segment_id: String,
    pub subject_id: String,
    pub experiment_condition_id: String,
    pub sample_quality: f32,
}

pub(crate) fn baseline_segment_ids(
    subject_id: &str,
    experiment_condition_id: &str,
    approved_segments: &[SegmentInput],
) -> Vec<String> {
    approved_segments
        .iter()
        .filter(|segment| segment.subject_id == subject_id)
        .filter(|segment| segment.experiment_condition_id == experiment_condition_id)
        .filter(|segment| segment.sample_quality >= PERSONAL_BASELINE_MIN_QUALITY)
        .map(|segment| segment.segment_id.clone())
        .collect()
}

pub(crate) fn comparison_label() -> &'static str {
    "本次与个人基线相比"
}
