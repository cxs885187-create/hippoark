import assert from "node:assert/strict";
import test from "node:test";

import { buildConsentConfirmation } from "../consent/consent-wizard-model.ts";
import { buildResearchCondition } from "./research-condition-model.ts";
import { createPreparationWorkspaceState, resetPreparationWorkspaceForSubject } from "./preparation-workspace-model.ts";
import type { PreparationWorkspaceState } from "./preparation-workspace-model.ts";

test("switching subjects clears confirmed consent, condition, and preflight state", () => {
  const current: PreparationWorkspaceState = {
    ...createPreparationWorkspaceState("subject-a"),
    consentConfirmation: buildConsentConfirmation({
      subjectId: "subject-a",
      selectedScopes: ["audio_recording", "transcription"],
      previousVersion: 0,
    }),
    condition: buildResearchCondition({
      subjectId: "subject-a",
      protocolId: "oral-memory-v1",
      operatorMode: "manual_researcher",
      encouragementEnabled: false,
      previousVersion: 0,
    }),
    checks: {
      ...createPreparationWorkspaceState("subject-a").checks,
      microphone: "pass",
    },
  };

  const next = resetPreparationWorkspaceForSubject(current, "subject-b");

  assert.equal(next.selectedSubjectId, "subject-b");
  assert.equal(next.consentConfirmation, null);
  assert.equal(next.condition, null);
  assert.deepEqual(next.checks, createPreparationWorkspaceState("subject-b").checks);
});
