import assert from "node:assert/strict";
import test from "node:test";

import {
  applyLiveEvent,
  beginTakeover,
  createLiveConsoleState,
  editCandidatePrompt,
  markSseDisconnected,
  reconnectRequestFromState,
  requestPromptApproval,
  TAKEOVER_ACTIVE_LABEL,
  WAITING_CONFIRMATION_LABEL,
} from "./event-stream.ts";

test("takeover cancels pending agent prompt before starting researcher control", () => {
  const state = createLiveConsoleState({
    sessionId: "session-a",
    candidatePrompt: {
      decisionId: "decision-a",
      prompt: "Ask about the demo garden.",
      reason: "Synthetic memory mentions weekend gardening.",
      safety: "passed",
      status: "pending",
    },
  });

  const takeover = beginTakeover(state, "op-takeover");

  assert.deepEqual(takeover.commands, [
    { type: "cancelPendingPrompt", sessionId: "session-a" },
    { type: "startTakeover", sessionId: "session-a" },
  ]);
  assert.equal(takeover.state.takeover.status, "requesting");
  assert.equal(takeover.state.agentSpeechBlocked, true);
  assert.equal(takeover.state.operations[0]?.label, WAITING_CONFIRMATION_LABEL);

  const confirmed = applyLiveEvent(takeover.state, {
    seq: 9,
    type: "takeover.started",
    sessionId: "session-a",
    operationId: "op-takeover",
  });

  assert.equal(confirmed.takeover.status, "active");
  assert.equal(confirmed.takeover.label, TAKEOVER_ACTIVE_LABEL);
  assert.equal(confirmed.agentSpeechBlocked, true);
  assert.equal(confirmed.candidatePrompt?.status, "blocked");
});

test("editing a prompt invalidates the old decision and requires a new safety gate pass", () => {
  const state = createLiveConsoleState({
    sessionId: "session-a",
    candidatePrompt: {
      decisionId: "decision-a",
      prompt: "Ask about the demo street market.",
      reason: "Synthetic transcript mentions a market.",
      safety: "passed",
      status: "pending",
    },
  });

  const edited = editCandidatePrompt(state, {
    nextDecisionId: "decision-b",
    prompt: "Ask about the demo school bus route.",
    reason: "Researcher edited for a safer synthetic topic.",
  });

  assert.equal(edited.candidatePrompt?.decisionId, "decision-b");
  assert.equal(edited.candidatePrompt?.safety, "pending");
  assert.equal(edited.candidatePrompt?.supersedesDecisionId, "decision-a");

  assert.throws(
    () => requestPromptApproval(edited, { decisionId: "decision-a", operationId: "op-old" }),
    /stale prompt decision/,
  );
  assert.throws(
    () => requestPromptApproval(edited, { decisionId: "decision-b", operationId: "op-unsafe" }),
    /safety gate has not passed/,
  );

  const safetyPassed = applyLiveEvent(edited, {
    seq: 10,
    type: "prompt.safety_passed",
    decisionId: "decision-b",
  });
  const approved = requestPromptApproval(safetyPassed, { decisionId: "decision-b", operationId: "op-approve" });

  assert.deepEqual(approved.commands, [
    {
      type: "approvePrompt",
      sessionId: "session-a",
      decisionId: "decision-b",
      prompt: "Ask about the demo school bus route.",
    },
  ]);
  assert.equal(approved.state.candidatePrompt?.status, "pending");
  assert.equal(approved.state.operations[0]?.label, WAITING_CONFIRMATION_LABEL);
});

test("sse disconnect preserves snapshot and reconnects from the last event without optimistic sends", () => {
  const state = createLiveConsoleState({
    sessionId: "session-a",
    lastEventSeq: 12,
    transcription: "Synthetic elder says the demo radio was loud.",
    candidatePrompt: {
      decisionId: "decision-a",
      prompt: "Ask about the demo radio.",
      reason: "Synthetic transcript mentions a radio.",
      safety: "passed",
      status: "pending",
    },
  });

  const offline = markSseDisconnected(state, "network lost");

  assert.equal(offline.connection.status, "offline");
  assert.equal(offline.lastEventSeq, 12);
  assert.equal(offline.transcription, "Synthetic elder says the demo radio was loud.");
  assert.deepEqual(reconnectRequestFromState(offline), { sessionId: "session-a", afterSeq: 12 });

  const approval = requestPromptApproval(offline, { decisionId: "decision-a", operationId: "op-approve" });

  assert.equal(approval.state.candidatePrompt?.status, "pending");
  assert.equal(approval.state.operations[0]?.status, "waiting_confirmation");
  assert.equal(approval.state.operations[0]?.label, WAITING_CONFIRMATION_LABEL);
});
