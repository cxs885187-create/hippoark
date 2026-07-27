use chrono::{DateTime, Utc};

use crate::{L1AtomType, SearchTask, Sensitivity};

const RRF_K: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScoreBreakdown {
    keyword: f64,
    semantic: f64,
    task: f64,
    importance: f64,
    evidence: f64,
    recency: f64,
    conflict: f64,
    sensitivity: f64,
}

impl ScoreBreakdown {
    pub fn keyword(self) -> f64 {
        self.keyword
    }
    pub fn semantic(self) -> f64 {
        self.semantic
    }
    pub fn task(self) -> f64 {
        self.task
    }
    pub fn importance(self) -> f64 {
        self.importance
    }
    pub fn evidence(self) -> f64 {
        self.evidence
    }
    pub fn recency(self) -> f64 {
        self.recency
    }
    pub fn conflict(self) -> f64 {
        self.conflict
    }
    pub fn sensitivity(self) -> f64 {
        self.sensitivity
    }

    pub(crate) fn total(self) -> f64 {
        self.keyword
            + self.semantic
            + 0.10 * self.task
            + 0.20 * self.importance
            + 0.15 * self.evidence
            + 0.05 * self.recency
            + self.conflict
            + self.sensitivity
    }
}

pub(crate) struct RankInput {
    pub keyword_rank: Option<usize>,
    pub semantic_rank: Option<usize>,
    pub atom_type: L1AtomType,
    pub task: SearchTask,
    pub importance: f64,
    pub confidence: f64,
    pub created_at: DateTime<Utc>,
    pub as_of: DateTime<Utc>,
    pub unresolved_conflict: bool,
    pub sensitivity: Sensitivity,
}

pub(crate) fn score(input: RankInput) -> ScoreBreakdown {
    let age_days = input
        .as_of
        .signed_duration_since(input.created_at)
        .num_days()
        .max(0) as f64;
    ScoreBreakdown {
        keyword: rrf(input.keyword_rank),
        semantic: rrf(input.semantic_rank),
        task: task_relevance(input.task, input.atom_type),
        importance: input.importance,
        evidence: input.confidence,
        recency: 1.0 / (1.0 + age_days / 30.0),
        conflict: if input.unresolved_conflict {
            -0.25
        } else {
            0.0
        },
        sensitivity: match input.sensitivity {
            Sensitivity::Standard => 0.0,
            Sensitivity::Sensitive => -0.10,
            Sensitivity::HighlySensitive => -0.25,
        },
    }
}

fn task_relevance(task: SearchTask, atom_type: L1AtomType) -> f64 {
    match (task, atom_type) {
        (SearchTask::LifeReview, L1AtomType::BiographicalFact | L1AtomType::EpisodicEvent)
        | (
            SearchTask::ConversationSupport,
            L1AtomType::Preference
            | L1AtomType::InteractionInstruction
            | L1AtomType::SensitiveBoundary,
        )
        | (SearchTask::FamilyStory, L1AtomType::Relationship | L1AtomType::EpisodicEvent)
        | (SearchTask::ResearchRecall, L1AtomType::TacitKnowledge | L1AtomType::WisdomCandidate) => {
            1.0
        }
        _ => 0.25,
    }
}

fn rrf(rank: Option<usize>) -> f64 {
    rank.map_or(0.0, |rank| 1.0 / (RRF_K + rank as f64))
}
