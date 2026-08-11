#![forbid(unsafe_code)]

mod baseline;
mod features;

pub use baseline::{PERSONAL_BASELINE_MIN_QUALITY, PersonalBaselineSegment};
pub use features::{
    AnalyticsError, AnalyticsInput, AnalyticsObservation, AnalyticsObservationKind,
    AnalyticsReport, ResearchObservation, SegmentInput, analyze,
};
