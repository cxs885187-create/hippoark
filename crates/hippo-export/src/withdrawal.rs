use crate::ExportError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WithdrawalAction {
    FreezeExternalAccess,
    RetractFactObjects,
    ClearEvidenceFiles,
    ClearMemoryIndexes,
    RebuildScenePersona,
    RevokeExportPackages,
    ScanCachesAndLogs,
    WriteBodylessCompletionRecord,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WithdrawalStepStatus {
    Succeeded,
    Failed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WithdrawalStatus {
    Completed,
    ManualRemediation,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WithdrawalStep {
    pub action: WithdrawalAction,
    pub status: WithdrawalStepStatus,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WithdrawalReport {
    pub subject_id: String,
    pub status: WithdrawalStatus,
    pub subject_visibility: String,
    pub steps: Vec<WithdrawalStep>,
    pub failed_action: Option<WithdrawalAction>,
    pub completion_record_body: Option<String>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WithdrawalService {
    failing_step: Option<WithdrawalAction>,
}

impl WithdrawalService {
    pub fn new() -> Self {
        Self { failing_step: None }
    }

    pub fn with_failing_step(mut self, action: WithdrawalAction) -> Self {
        self.failing_step = Some(action);
        self
    }

    pub fn withdraw_subject(&self, subject_id: &str) -> Result<WithdrawalReport, ExportError> {
        let mut steps = Vec::new();
        for action in ordered_actions() {
            if Some(action) == self.failing_step {
                steps.push(WithdrawalStep {
                    action,
                    status: WithdrawalStepStatus::Failed,
                });
                return Ok(WithdrawalReport {
                    subject_id: subject_id.to_owned(),
                    status: WithdrawalStatus::ManualRemediation,
                    subject_visibility: "hidden".to_owned(),
                    steps,
                    failed_action: Some(action),
                    completion_record_body: None,
                });
            }

            steps.push(WithdrawalStep {
                action,
                status: WithdrawalStepStatus::Succeeded,
            });
        }

        Ok(WithdrawalReport {
            subject_id: subject_id.to_owned(),
            status: WithdrawalStatus::Completed,
            subject_visibility: "hidden".to_owned(),
            steps,
            failed_action: None,
            completion_record_body: None,
        })
    }
}

fn ordered_actions() -> [WithdrawalAction; 8] {
    [
        WithdrawalAction::FreezeExternalAccess,
        WithdrawalAction::RetractFactObjects,
        WithdrawalAction::ClearEvidenceFiles,
        WithdrawalAction::ClearMemoryIndexes,
        WithdrawalAction::RebuildScenePersona,
        WithdrawalAction::RevokeExportPackages,
        WithdrawalAction::ScanCachesAndLogs,
        WithdrawalAction::WriteBodylessCompletionRecord,
    ]
}
