import assert from "node:assert/strict";
import test from "node:test";

import { buildConsentConfirmation } from "../src/features/consent/consent-wizard-model.ts";
import { buildResearchCondition } from "../src/features/prepare/research-condition-model.ts";
import { evaluateLaunchGate } from "../src/features/prepare/session-launcher-model.ts";

test("session preparation blocks launch before required consent is confirmed", () => {
  const gate = evaluateLaunchGate({
    subjectId: "subject-a",
    consentConfirmation: null,
    condition: buildResearchCondition({
      subjectId: "subject-a",
      protocolId: "oral-memory-v1",
      operatorMode: "manual_researcher",
      encouragementEnabled: false,
      previousVersion: 0,
    }),
    checks: {
      microphone: "pass",
      trial_recording: "pass",
      disk_space: "pass",
      fact_ledger: "pass",
      dpapi_key: "pass",
      asr: "pass",
      model: "pass",
      memory: "pass",
      network: "pass",
    },
  });

  assert.equal(gate.canLaunch, false);
  assert.deepEqual(gate.blockers, ["尚未确认授权范围"]);
});

test("session preparation exposes manual degradation reasons without blocking hard-gate success", () => {
  const gate = evaluateLaunchGate({
    subjectId: "subject-a",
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
      microphone: "pass",
      trial_recording: "pass",
      disk_space: "pass",
      fact_ledger: "pass",
      dpapi_key: "pass",
      asr: "fail",
      model: "fail",
      memory: "fail",
      network: "pass",
    },
  });

  assert.equal(gate.canLaunch, true);
  assert.equal(gate.mode, "manual_degraded");
  assert.deepEqual(gate.degradationReasons, ["ASR 不可用", "模型不可用", "Memory 不可用"]);
});
