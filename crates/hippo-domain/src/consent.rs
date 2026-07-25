use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsentScope {
    AudioRecording,
    Transcription,
    LocalAgentUse,
    ExternalModel,
    ResearchUse,
    FamilyAuthorization,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", content = "scopes", rename_all = "snake_case")]
pub enum ConsentState {
    Draft,
    Confirmed,
    Active(BTreeSet<ConsentScope>),
    Paused(BTreeSet<ConsentScope>),
    ScopeReduced(BTreeSet<ConsentScope>),
    Completed,
    Withdrawn,
}

#[derive(Clone, Debug, Eq, Error, PartialEq)]
pub enum ConsentError {
    #[error("consent scopes must not be empty")]
    EmptyScopes,
    #[error("consent transition would grant a new scope")]
    ScopeExpansion,
    #[error("scope reduction must remove at least one scope")]
    ScopesNotReduced,
    #[error("consent transition must preserve the current scopes")]
    ScopeMismatch,
    #[error("consent cannot transition from {from} to {to}")]
    InvalidTransition {
        from: &'static str,
        to: &'static str,
    },
}

impl ConsentState {
    pub fn active(scopes: impl IntoIterator<Item = ConsentScope>) -> Self {
        Self::Active(scopes.into_iter().collect())
    }

    pub fn scope_reduced(scopes: impl IntoIterator<Item = ConsentScope>) -> Self {
        Self::ScopeReduced(scopes.into_iter().collect())
    }

    pub fn scopes(&self) -> Option<&BTreeSet<ConsentScope>> {
        match self {
            Self::Active(scopes) | Self::Paused(scopes) | Self::ScopeReduced(scopes) => {
                Some(scopes)
            }
            _ => None,
        }
    }

    pub fn allows(&self, scope: ConsentScope) -> bool {
        match self {
            Self::Active(scopes) | Self::ScopeReduced(scopes) => scopes.contains(&scope),
            _ => false,
        }
    }

    pub fn pause(&self) -> Result<Self, ConsentError> {
        let scopes = self.scopes().cloned().unwrap_or_default();
        self.transition_to(Self::Paused(scopes))
    }

    pub fn resume(&self) -> Result<Self, ConsentError> {
        let scopes = self.scopes().cloned().unwrap_or_default();
        self.transition_to(Self::Active(scopes))
    }

    pub fn reduce_scopes(
        &self,
        scopes: impl IntoIterator<Item = ConsentScope>,
    ) -> Result<Self, ConsentError> {
        let scopes = scopes.into_iter().collect();
        let candidate = match self {
            Self::Paused(_) => Self::Paused(scopes),
            _ => Self::ScopeReduced(scopes),
        };
        self.transition_to(candidate)
    }

    pub fn transition_to(&self, next: Self) -> Result<Self, ConsentError> {
        let result = match (self, &next) {
            (Self::Draft, Self::Confirmed) => Ok(()),
            (Self::Confirmed, Self::Active(scopes)) => validate_non_empty(scopes),
            (Self::Active(current), Self::Paused(candidate)) => {
                validate_same_scopes(current, candidate)
            }
            (Self::Active(current), Self::ScopeReduced(candidate)) => {
                validate_reduction(current, candidate)
            }
            (Self::Active(_), Self::Completed) => Ok(()),
            (Self::Paused(current), Self::Active(candidate)) => {
                validate_same_scopes(current, candidate)
            }
            (Self::Paused(current), Self::Paused(candidate)) => {
                validate_reduction(current, candidate)
            }
            (Self::Paused(_), Self::Completed) => Ok(()),
            (Self::ScopeReduced(current), Self::Active(candidate))
            | (Self::ScopeReduced(current), Self::Paused(candidate)) => {
                validate_same_scopes(current, candidate)
            }
            (Self::ScopeReduced(current), Self::ScopeReduced(candidate)) => {
                validate_reduction(current, candidate)
            }
            (Self::ScopeReduced(_), Self::Completed) => Ok(()),
            (
                Self::Draft
                | Self::Confirmed
                | Self::Active(_)
                | Self::Paused(_)
                | Self::ScopeReduced(_)
                | Self::Completed,
                Self::Withdrawn,
            ) => Ok(()),
            _ => Err(ConsentError::InvalidTransition {
                from: self.status_name(),
                to: next.status_name(),
            }),
        };

        result.map(|()| next)
    }

    fn status_name(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Confirmed => "confirmed",
            Self::Active(_) => "active",
            Self::Paused(_) => "paused",
            Self::ScopeReduced(_) => "scope_reduced",
            Self::Completed => "completed",
            Self::Withdrawn => "withdrawn",
        }
    }
}

fn validate_non_empty(scopes: &BTreeSet<ConsentScope>) -> Result<(), ConsentError> {
    if scopes.is_empty() {
        Err(ConsentError::EmptyScopes)
    } else {
        Ok(())
    }
}

fn validate_same_scopes(
    current: &BTreeSet<ConsentScope>,
    candidate: &BTreeSet<ConsentScope>,
) -> Result<(), ConsentError> {
    if current == candidate {
        Ok(())
    } else if !candidate.is_subset(current) {
        Err(ConsentError::ScopeExpansion)
    } else {
        Err(ConsentError::ScopeMismatch)
    }
}

fn validate_reduction(
    current: &BTreeSet<ConsentScope>,
    candidate: &BTreeSet<ConsentScope>,
) -> Result<(), ConsentError> {
    validate_non_empty(candidate)?;
    if !candidate.is_subset(current) {
        Err(ConsentError::ScopeExpansion)
    } else if candidate == current {
        Err(ConsentError::ScopesNotReduced)
    } else {
        Ok(())
    }
}
