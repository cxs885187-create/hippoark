use serde::{Deserialize, Serialize};

pub const MIN_CONFIDENCE_FOR_AUTO_APPROVE: f32 = 0.75;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct QualitySignals {
    pub low_volume: bool,
    pub long_silence: bool,
    pub truncated: bool,
    pub confidence: f32,
}

impl QualitySignals {
    pub fn needs_review(&self) -> bool {
        self.low_volume
            || self.long_silence
            || self.truncated
            || !self.has_valid_confidence()
            || self.confidence < MIN_CONFIDENCE_FOR_AUTO_APPROVE
    }

    pub fn has_valid_confidence(&self) -> bool {
        self.confidence.is_finite() && (0.0..=1.0).contains(&self.confidence)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityDecision {
    AutoApprove,
    HumanReview,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QualityAssessment {
    pub decision: QualityDecision,
    pub reasons: Vec<String>,
    pub signals: QualitySignals,
}

impl QualityAssessment {
    pub fn needs_review(&self) -> bool {
        self.decision == QualityDecision::HumanReview
    }
}

pub fn assess(signals: QualitySignals) -> QualityAssessment {
    let mut reasons = Vec::new();

    if !signals.has_valid_confidence() {
        reasons.push("confidence is not finite or outside [0.0, 1.0]".to_owned());
    } else if signals.confidence < MIN_CONFIDENCE_FOR_AUTO_APPROVE {
        reasons.push(format!(
            "confidence below threshold ({:.2} < {:.2})",
            signals.confidence, MIN_CONFIDENCE_FOR_AUTO_APPROVE
        ));
    }
    if signals.low_volume {
        reasons.push("low volume".to_owned());
    }
    if signals.long_silence {
        reasons.push("long silence".to_owned());
    }
    if signals.truncated {
        reasons.push("truncated".to_owned());
    }

    let decision = if reasons.is_empty() {
        QualityDecision::AutoApprove
    } else {
        QualityDecision::HumanReview
    };

    QualityAssessment {
        decision,
        reasons,
        signals,
    }
}
