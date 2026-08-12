import assert from "node:assert/strict";
import test from "node:test";

import { buildConsentConfirmation } from "../consent/consent-wizard-model.ts";
import { buildResearchCondition } from "./research-condition-model.ts";
import { buildSessionLaunchPlan, evaluateLaunchGate } from "./session-launcher-model.ts";

test("blocks session creation until required consent scopes and hard preflight gates pass", () => {
  const result = evaluateLaunchGate({
    subjectId: "subject-a",
    consentConfirmation: buildConsentConfirmation({
      subjectId: "subject-a",
      selectedScopes: ["audio_recording"],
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
      fact_ledger: "fail",
      dpapi_key: "pass",
      asr: "pass",
      model: "pass",
      memory: "pass",
      network: "pass",
    },
  });

  assert.equal(result.canLaunch, false);
  assert.deepEqual(result.blockers, ["缺少授权：转录文本", "事实账本不可用"]);
});

test("allows clearly marked manual degradation when ASR, model, or Memory are unavailable", () => {
  const result = evaluateLaunchGate({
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

  assert.equal(result.canLaunch, true);
  assert.equal(result.mode, "manual_degraded");
  assert.deepEqual(result.degradationReasons, ["ASR 不可用", "模型不可用", "Memory 不可用"]);
});

test("does not treat draft checkbox selection as confirmed consent", () => {
  const result = evaluateLaunchGate({
    subjectId: "subject-a",
    consentConfirmation: null,
    draftConsentScopes: ["audio_recording", "transcription"],
    condition: buildResearchCondition({
      subjectId: "subject-a",
      protocolId: "oral-memory-v1",
      operatorMode: "manual_researcher",
      encouragementEnabled: false,
      previousVersion: 0,
    }),
    checks: allChecks("pass"),
  });

  assert.equal(result.canLaunch, false);
  assert.deepEqual(result.blockers, ["尚未确认授权范围"]);
});

test("does not reuse one subject's consent or condition for another subject", () => {
  const result = evaluateLaunchGate({
    subjectId: "subject-b",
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
    checks: allChecks("pass"),
  });

  assert.equal(result.canLaunch, false);
  assert.deepEqual(result.blockers, ["授权不属于当前受试者", "研究条件不属于当前受试者"]);
});

test("supervised agent mode requires local agent consent and a fixed condition", () => {
  const result = evaluateLaunchGate({
    subjectId: "subject-a",
    consentConfirmation: buildConsentConfirmation({
      subjectId: "subject-a",
      selectedScopes: ["audio_recording", "transcription"],
      previousVersion: 0,
    }),
    condition: buildResearchCondition({
      subjectId: "subject-a",
      protocolId: "oral-memory-v1",
      operatorMode: "supervised_agent",
      encouragementEnabled: false,
      previousVersion: 0,
    }),
    checks: allChecks("pass"),
  });

  assert.equal(result.canLaunch, false);
  assert.deepEqual(result.blockers, ["缺少授权：本地智能体使用"]);
});

test("degradable checks must be explicitly passed or failed before launch", () => {
  const result = evaluateLaunchGate({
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
      ...allChecks("pass"),
      asr: "unchecked",
      model: "unchecked",
      memory: "unchecked",
    },
  });

  assert.equal(result.canLaunch, false);
  assert.deepEqual(result.blockers, ["ASR未检查", "模型未检查", "Memory未检查"]);
});

test("trial recording playback is part of the required device preflight", () => {
  const result = evaluateLaunchGate({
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
      disk_space: "pass",
      fact_ledger: "pass",
      dpapi_key: "pass",
      asr: "pass",
      model: "pass",
      memory: "pass",
      network: "pass",
      trial_recording: "unchecked",
    },
  });

  assert.equal(result.canLaunch, false);
  assert.deepEqual(result.blockers, ["试录回放未检查"]);
});

test("builds a launch plan that creates a pairing code for the new interview session", () => {
  const plan = buildSessionLaunchPlan({
    subjectId: "subject-a",
    consentConfirmation: buildConsentConfirmation({
      subjectId: "subject-a",
      selectedScopes: ["audio_recording", "transcription", "local_agent_use"],
      previousVersion: 0,
    }),
    condition: buildResearchCondition({
      subjectId: "subject-a",
      protocolId: "oral-memory-v1",
      operatorMode: "supervised_agent",
      encouragementEnabled: false,
      previousVersion: 0,
    }),
    now: () => new Date("2026-08-11T09:30:00.000Z"),
  });

  assert.equal(plan.sessionId, "subject-a-20260811093000");
  assert.equal(plan.pairingCodePath, "/api/v1/sessions/subject-a-20260811093000/pairing-codes");
  assert.deepEqual(plan.pairingRequest, {
    condition_version: "subject-a-condition-v1",
    consent_version: "subject-a-consent-v1",
    launch_mode: "ready",
    subject_id: "subject-a",
  });
  assert.equal(plan.elderUrl, "/elder?session_id=subject-a-20260811093000&subject_id=subject-a");
  assert.equal(plan.liveUrl, "/live?session_id=subject-a-20260811093000&subject_id=subject-a");
});

function allChecks(status: "pass" | "fail" | "unchecked") {
  return {
    microphone: status,
    trial_recording: status,
    disk_space: status,
    fact_ledger: status,
    dpapi_key: status,
    asr: status,
    model: status,
    memory: status,
    network: status,
  };
}
