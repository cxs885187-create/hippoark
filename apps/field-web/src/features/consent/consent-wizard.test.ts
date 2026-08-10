import assert from "node:assert/strict";
import test from "node:test";

import { fakeConsentApi } from "../../test/fakes.ts";
import { buildConsentConfirmation, consentScopeCatalog } from "./consent-wizard-model.ts";

test("does not enable external model use when only local collection is accepted", async () => {
  const api = fakeConsentApi();
  const confirmation = buildConsentConfirmation({
    subjectId: "subject-a",
    selectedScopes: ["audio_recording", "local_agent_use"],
    previousVersion: 0,
    now: () => new Date("2026-07-31T00:00:00.000Z"),
  });

  await api.confirm(confirmation);

  assert.deepEqual(api.confirmations[0]?.scopes, ["audio_recording", "local_agent_use"]);
  assert.equal(api.confirmations[0]?.scopes.includes("external_model"), false);
  assert.equal(api.confirmations[0]?.consentVersion, "subject-a-consent-v1");
});

test("lists every consent scope as an explicit independent choice", () => {
  assert.deepEqual(
    consentScopeCatalog.map((scope) => scope.id),
    [
      "audio_recording",
      "transcription",
      "local_agent_use",
      "language_research",
      "knowledge_asset",
      "family_sharing",
      "research_export",
      "competition_demo",
      "external_model",
    ],
  );
});
