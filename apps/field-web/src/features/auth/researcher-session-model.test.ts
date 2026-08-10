import assert from "node:assert/strict";
import test from "node:test";

import { createResearcherSessionProbe } from "./researcher-session-model.ts";

test("treats a successful protected request as an authenticated researcher session", async () => {
  const probe = createResearcherSessionProbe(async (path, options) => {
    assert.equal(path, "/api/v1/subjects");
    assert.equal(options.method, "GET");
    return { subjects: [] };
  });

  await assert.doesNotReject(async () => {
    assert.equal(await probe(), true);
  });
});

test("treats a rejected protected request as an unauthenticated researcher session", async () => {
  const probe = createResearcherSessionProbe(async () => {
    throw new Error("401 Unauthorized");
  });

  assert.equal(await probe(), false);
});
