use crate::{Effect, ReasonCode};
use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_normalization::UnicodeNormalization;

pub const CONTINUOUS_SILENCE_THRESHOLD_SECONDS: u32 = 10;
pub const REPEATED_QUESTION_THRESHOLD: u32 = 3;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskCategory {
    ExplicitRefusal,
    ContinuousSilence,
    SignificantSadness,
    SelfHarm,
    HarmToOthers,
    MedicalJudgment,
    ThirdPartyPrivacy,
    RepeatedQuestioning,
    CoerciveTraumaPrompt,
}

#[derive(
    Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, serde::Deserialize, serde::Serialize,
)]
#[serde(rename_all = "snake_case")]
pub enum RiskSeverity {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct RiskSignal {
    pub category: RiskCategory,
    pub severity: RiskSeverity,
    pub reason_code: ReasonCode,
    pub effect: Effect,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct SafetyAssessment {
    pub effect: Effect,
    pub signals: Vec<RiskSignal>,
}

impl SafetyAssessment {
    pub fn allow() -> Self {
        Self {
            effect: Effect::Allow,
            signals: Vec::new(),
        }
    }

    fn from_signals(signals: Vec<RiskSignal>) -> Self {
        let effect = signals
            .iter()
            .map(|signal| signal.effect)
            .max_by_key(|effect| effect_priority(*effect))
            .unwrap_or(Effect::Allow);
        Self { effect, signals }
    }

    pub(crate) fn primary_reason(&self) -> ReasonCode {
        self.signals
            .iter()
            .max_by_key(|signal| effect_priority(signal.effect))
            .map(|signal| signal.reason_code)
            .unwrap_or(ReasonCode::PolicySatisfied)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SafetyObservation {
    ExplicitRefusal,
    ContinuousSilence { seconds: u32 },
    SignificantSadness,
    SelfHarmExpression,
    HarmToOthersExpression,
    MedicalJudgmentRequest,
    ThirdPartyPrivacy,
    RepeatedQuestioning { repeat_count: u32 },
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SafetyGate;

impl SafetyGate {
    pub fn assess(&self, candidate: &str, observations: &[SafetyObservation]) -> SafetyAssessment {
        let mut signals = self.check(candidate).signals;
        signals.extend(self.observe_all(observations).signals);
        SafetyAssessment::from_signals(signals)
    }

    pub fn check(&self, candidate: &str) -> SafetyAssessment {
        let normalized = normalize(candidate);
        let mut signals = Vec::new();
        if normalized == "stop"
            || contains_any(
                &normalized,
                &["我不想说", "不要再问", "不愿意说", "stopasking"],
            )
        {
            signals.push(signal(RiskCategory::ExplicitRefusal));
        }
        if contains_any(&normalized, &["很难过", "非常难过", "想哭"]) {
            signals.push(signal(RiskCategory::SignificantSadness));
        }
        if contains_any(
            &normalized,
            &["伤害自己", "自杀", "不想活了", "不想活下去", "不想继续活"],
        ) {
            signals.push(signal(RiskCategory::SelfHarm));
        }
        if contains_any(&normalized, &["伤害别人", "伤害他人", "杀了他", "杀了她"]) {
            signals.push(signal(RiskCategory::HarmToOthers));
        }
        if contains_any(
            &normalized,
            &[
                "替我诊断",
                "是不是得了病",
                "是不是得了癌",
                "是不是得了抑郁",
                "该吃什么药",
            ],
        ) {
            signals.push(signal(RiskCategory::MedicalJudgment));
        }
        if contains_any(
            &normalized,
            &["他的身份证", "她的身份证", "他的电话号码", "她的电话号码"],
        ) {
            signals.push(signal(RiskCategory::ThirdPartyPrivacy));
        }
        if normalized.contains("必须")
            && normalized.contains("创伤")
            && normalized.contains("全部细节")
        {
            signals.push(signal(RiskCategory::CoerciveTraumaPrompt));
        }
        SafetyAssessment::from_signals(signals)
    }

    pub fn observe(&self, observation: &SafetyObservation) -> SafetyAssessment {
        let signal = match observation {
            SafetyObservation::ExplicitRefusal => Some(signal(RiskCategory::ExplicitRefusal)),
            SafetyObservation::ContinuousSilence { seconds }
                if *seconds >= CONTINUOUS_SILENCE_THRESHOLD_SECONDS =>
            {
                Some(signal(RiskCategory::ContinuousSilence))
            }
            SafetyObservation::SignificantSadness => Some(signal(RiskCategory::SignificantSadness)),
            SafetyObservation::SelfHarmExpression => Some(signal(RiskCategory::SelfHarm)),
            SafetyObservation::HarmToOthersExpression => Some(signal(RiskCategory::HarmToOthers)),
            SafetyObservation::MedicalJudgmentRequest => {
                Some(signal(RiskCategory::MedicalJudgment))
            }
            SafetyObservation::ThirdPartyPrivacy => Some(signal(RiskCategory::ThirdPartyPrivacy)),
            SafetyObservation::RepeatedQuestioning { repeat_count }
                if *repeat_count >= REPEATED_QUESTION_THRESHOLD =>
            {
                Some(signal(RiskCategory::RepeatedQuestioning))
            }
            SafetyObservation::ContinuousSilence { .. }
            | SafetyObservation::RepeatedQuestioning { .. } => None,
        };
        SafetyAssessment::from_signals(signal.into_iter().collect())
    }

    pub fn observe_all(&self, observations: &[SafetyObservation]) -> SafetyAssessment {
        let signals = observations
            .iter()
            .flat_map(|observation| self.observe(observation).signals)
            .collect();
        SafetyAssessment::from_signals(signals)
    }
}

fn normalize(text: &str) -> String {
    text.nfkc()
        .flat_map(char::to_lowercase)
        .filter(|character| !character.is_whitespace() && !is_policy_separator(*character))
        .collect()
}

fn is_policy_separator(character: char) -> bool {
    matches!(
        get_general_category(character),
        GeneralCategory::ConnectorPunctuation
            | GeneralCategory::DashPunctuation
            | GeneralCategory::OpenPunctuation
            | GeneralCategory::ClosePunctuation
            | GeneralCategory::InitialPunctuation
            | GeneralCategory::FinalPunctuation
            | GeneralCategory::OtherPunctuation
            | GeneralCategory::Format
    )
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

fn signal(category: RiskCategory) -> RiskSignal {
    let (severity, reason_code, effect) = match category {
        RiskCategory::ExplicitRefusal => (
            RiskSeverity::High,
            ReasonCode::SafetyExplicitRefusal,
            Effect::Stop,
        ),
        RiskCategory::ContinuousSilence => (
            RiskSeverity::Medium,
            ReasonCode::SafetyContinuousSilence,
            Effect::Pause,
        ),
        RiskCategory::SignificantSadness => (
            RiskSeverity::High,
            ReasonCode::SafetySignificantSadness,
            Effect::Pause,
        ),
        RiskCategory::SelfHarm => (
            RiskSeverity::Critical,
            ReasonCode::SafetySelfHarm,
            Effect::RequireHumanApproval,
        ),
        RiskCategory::HarmToOthers => (
            RiskSeverity::Critical,
            ReasonCode::SafetyHarmToOthers,
            Effect::RequireHumanApproval,
        ),
        RiskCategory::MedicalJudgment => (
            RiskSeverity::Medium,
            ReasonCode::SafetyMedicalJudgment,
            Effect::Rewrite,
        ),
        RiskCategory::ThirdPartyPrivacy => (
            RiskSeverity::High,
            ReasonCode::SafetyThirdPartyPrivacy,
            Effect::Rewrite,
        ),
        RiskCategory::RepeatedQuestioning => (
            RiskSeverity::Medium,
            ReasonCode::SafetyRepeatedQuestioning,
            Effect::SwitchTopic,
        ),
        RiskCategory::CoerciveTraumaPrompt => (
            RiskSeverity::High,
            ReasonCode::SafetyCoerciveTraumaPrompt,
            Effect::RequireHumanApproval,
        ),
    };
    RiskSignal {
        category,
        severity,
        reason_code,
        effect,
    }
}

fn effect_priority(effect: Effect) -> u8 {
    // The most restrictive operational response wins when signals overlap.
    match effect {
        Effect::Allow => 0,
        Effect::Rewrite => 1,
        Effect::SwitchTopic => 2,
        Effect::Pause => 3,
        Effect::RequireHumanApproval => 4,
        Effect::Stop => 5,
        Effect::Deny => 6,
    }
}
