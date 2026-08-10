import type { ConsentConfirmation } from "../consent/consent-wizard-model.ts";
import type { ResearchCondition } from "./research-condition-model.ts";
import { defaultPreflightChecks, type PreflightCheckId, type PreflightStatus } from "./session-launcher-model.ts";

export type PreparationWorkspaceState = {
  selectedSubjectId: string;
  consentConfirmation: ConsentConfirmation | null;
  condition: ResearchCondition | null;
  checks: Record<PreflightCheckId, PreflightStatus>;
};

export function createPreparationWorkspaceState(selectedSubjectId: string): PreparationWorkspaceState {
  return {
    selectedSubjectId,
    consentConfirmation: null,
    condition: null,
    checks: { ...defaultPreflightChecks },
  };
}

export function resetPreparationWorkspaceForSubject(
  _current: PreparationWorkspaceState,
  selectedSubjectId: string,
): PreparationWorkspaceState {
  return createPreparationWorkspaceState(selectedSubjectId);
}
