#![forbid(unsafe_code)]

mod baseline;
mod features;

pub use baseline::{PersonalBaselineSegment, PERSONAL_BASELINE_MIN_QUALITY};
pub use features::{
    analyze, AnalyticsError, AnalyticsInput, AnalyticsObservation, AnalyticsObservationKind,
    AnalyticsReport, ResearchObservation, SegmentInput,
};
