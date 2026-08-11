use thiserror::Error;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceSpan {
    segment_id: String,
    start_seconds: u32,
    end_seconds: u32,
}

impl SourceSpan {
    pub fn synthetic(segment_id: impl Into<String>, start_seconds: u32, end_seconds: u32) -> Self {
        Self {
            segment_id: segment_id.into(),
            start_seconds,
            end_seconds,
        }
    }

    pub fn segment_id(&self) -> &str {
        &self.segment_id
    }

    pub fn start_seconds(&self) -> u32 {
        self.start_seconds
    }

    pub fn end_seconds(&self) -> u32 {
        self.end_seconds
    }

    fn is_valid(&self) -> bool {
        !self.segment_id.trim().is_empty() && self.start_seconds < self.end_seconds
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EvidenceLevel {
    SourceSpan,
    ModelInterpretation,
    WisdomQuote,
    PersonaMemory,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AssetReviewState {
    Reviewed,
    NeedsHumanReview,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AssetClaimKind {
    Fact,
    Attribution,
    WisdomQuote,
    PersonaFact,
}

#[derive(Clone, Debug, Eq, Error, PartialEq)]
pub enum AssetError {
    #[error("at least one reviewed source span is required")]
    MissingEvidence,
    #[error("persona claims cannot be promoted into unsourced facts")]
    PersonaClaimCannotCreateFact,
    #[error("source spans must have valid transcript time ranges")]
    InvalidSourceSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetClaim {
    text: String,
    kind: AssetClaimKind,
    source_spans: Vec<SourceSpan>,
    original_quote: Option<String>,
    evidence_level: EvidenceLevel,
    review_state: AssetReviewState,
    persona_claim_id: Option<String>,
}

impl AssetClaim {
    pub fn fact(text: impl Into<String>, source_spans: Vec<SourceSpan>) -> Self {
        Self::new(
            text.into(),
            AssetClaimKind::Fact,
            source_spans,
            None,
            EvidenceLevel::SourceSpan,
            AssetReviewState::Reviewed,
            None,
        )
    }

    pub fn attribution(text: impl Into<String>, source_spans: Vec<SourceSpan>) -> Self {
        Self::new(
            text.into(),
            AssetClaimKind::Attribution,
            source_spans,
            None,
            EvidenceLevel::ModelInterpretation,
            AssetReviewState::NeedsHumanReview,
            None,
        )
    }

    pub fn wisdom_quote(original_quote: impl Into<String>, source_span: SourceSpan) -> Self {
        let original_quote = original_quote.into();
        Self::new(
            original_quote.clone(),
            AssetClaimKind::WisdomQuote,
            vec![source_span],
            Some(original_quote),
            EvidenceLevel::WisdomQuote,
            AssetReviewState::Reviewed,
            None,
        )
    }

    pub fn fact_from_persona(text: impl Into<String>, persona_claim_id: impl Into<String>) -> Self {
        Self::new(
            text.into(),
            AssetClaimKind::PersonaFact,
            Vec::new(),
            None,
            EvidenceLevel::PersonaMemory,
            AssetReviewState::NeedsHumanReview,
            Some(persona_claim_id.into()),
        )
    }

    pub fn validate(&self) -> Result<(), AssetError> {
        if matches!(self.kind, AssetClaimKind::PersonaFact) {
            return Err(AssetError::PersonaClaimCannotCreateFact);
        }

        if self.source_spans.is_empty() {
            return Err(AssetError::MissingEvidence);
        }

        if self.source_spans.iter().any(|span| !span.is_valid()) {
            return Err(AssetError::InvalidSourceSpan);
        }

        Ok(())
    }

    pub fn evidence_level(&self) -> EvidenceLevel {
        self.evidence_level
    }

    pub fn review_state(&self) -> AssetReviewState {
        self.review_state
    }

    pub fn original_quote(&self) -> Option<&str> {
        self.original_quote.as_deref()
    }

    pub fn source_spans(&self) -> &[SourceSpan] {
        &self.source_spans
    }

    pub fn persona_claim_id(&self) -> Option<&str> {
        self.persona_claim_id.as_deref()
    }

    fn new(
        text: String,
        kind: AssetClaimKind,
        source_spans: Vec<SourceSpan>,
        original_quote: Option<String>,
        evidence_level: EvidenceLevel,
        review_state: AssetReviewState,
        persona_claim_id: Option<String>,
    ) -> Self {
        Self {
            text,
            kind,
            source_spans,
            original_quote,
            evidence_level,
            review_state,
            persona_claim_id,
        }
    }
}
