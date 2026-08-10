import assert from "node:assert/strict";
import test from "node:test";

import type { ApiRequestOptions } from "../../lib/request.ts";
import { createResearcherLoginApi } from "./login-model.ts";
import type { FieldRequest } from "./login-model.ts";

test("researcher login posts credentials to the Field Server auth endpoint", async () => {
  const requests: Array<{ path: string; body: string | undefined; method: string | undefined }> = [];
  const request: FieldRequest = async <T>(path: string, options: ApiRequestOptions) => {
    requests.push({
      path,
      body: typeof options.body === "string" ? options.body : undefined,
      method: options.method,
    });

    return { ok: true, researcher_id: "researcher-a" } as T;
  };
  const api = createResearcherLoginApi(request);

  const result = await api.login({ account: "researcher-a", password: "correct horse battery staple" });

  assert.deepEqual(requests, [
    {
      path: "/api/v1/auth/login",
      method: "POST",
      body: JSON.stringify({
        researcher_id: "researcher-a",
        password: "correct horse battery staple",
      }),
    },
  ]);
  assert.equal(result.ok, true);
});

test("researcher login rejects empty credentials before calling the server", async () => {
  let requestCount = 0;
  const request: FieldRequest = async <T>() => {
    requestCount += 1;
    return { ok: true, researcher_id: "researcher-a" } as T;
  };
  const api = createResearcherLoginApi(request);

  const result = await api.login({ account: "", password: "" });

  assert.equal(requestCount, 0);
  assert.deepEqual(result, { ok: false, message: "请输入研究员账号和密码" });
});
