import assert from "node:assert/strict";
import test from "node:test";

import { fakePreparationApi } from "../../test/fakes.ts";
import { buildResearchCondition } from "./research-condition-model.ts";

test("records encouragement as a disclosed experiment condition", async () => {
  const api = fakePreparationApi();
  const condition = buildResearchCondition({
    subjectId: "subject-a",
    protocolId: "oral-memory-v1",
    operatorMode: "supervised_agent",
    encouragementEnabled: true,
    previousVersion: 0,
  });

  await api.setCondition(condition);

  assert.deepEqual(api.conditions[0], {
    subjectId: "subject-a",
    protocolId: "oral-memory-v1",
    operatorMode: "supervised_agent",
    feedbackPolicy: "encouragement_disclosed",
    separatesFeedbackFromActualProgress: true,
    conditionVersion: "subject-a-condition-v1",
  });
});

test("keeps neutral sessions separate from encouragement events", () => {
  const condition = buildResearchCondition({
    subjectId: "subject-a",
    protocolId: "oral-memory-v1",
    operatorMode: "manual_researcher",
    encouragementEnabled: false,
    previousVersion: 2,
  });

  assert.equal(condition.feedbackPolicy, "neutral");
  assert.equal(condition.separatesFeedbackFromActualProgress, true);
  assert.equal(condition.conditionVersion, "subject-a-condition-v3");
});
