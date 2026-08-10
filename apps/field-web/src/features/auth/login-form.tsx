"use client";

import { FormEvent, useState } from "react";

import { createResearcherLoginApi, LoginApi } from "./login-model.ts";

const fieldServerLoginApi = createResearcherLoginApi();

export function LoginForm({ api = fieldServerLoginApi }: { api?: LoginApi }) {
  const [account, setAccount] = useState("");
  const [password, setPassword] = useState("");
  const [message, setMessage] = useState("登录会调用本地 Field Server，并由服务端写入 HttpOnly Cookie。");
  const [isSubmitting, setIsSubmitting] = useState(false);

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setIsSubmitting(true);

    const result = await api.login({ account, password });
    setMessage(result.message);
    setIsSubmitting(false);

    if (result.ok) {
      window.location.assign("/today");
    }
  }

  return (
    <form className="mt-7 grid gap-4" onSubmit={handleSubmit}>
      <label className="grid gap-2 text-sm font-semibold">
        研究员账号
        <input
          className="rounded-2xl border border-[var(--line)] px-4 py-3 font-normal"
          onChange={(event) => setAccount(event.target.value)}
          placeholder="请输入账号"
          value={account}
        />
      </label>
      <label className="grid gap-2 text-sm font-semibold">
        密码
        <input
          className="rounded-2xl border border-[var(--line)] px-4 py-3 font-normal"
          onChange={(event) => setPassword(event.target.value)}
          placeholder="请输入密码"
          type="password"
          value={password}
        />
      </label>
      <button
        className="rounded-full bg-[var(--accent)] px-5 py-3 font-semibold text-white disabled:cursor-not-allowed disabled:opacity-60"
        disabled={isSubmitting}
        type="submit"
      >
        {isSubmitting ? "正在验证" : "进入工作站"}
      </button>
      <p className="rounded-2xl bg-[var(--accent-soft)] px-4 py-3 text-sm leading-6 text-[var(--muted)]" role="status">
        {message}
      </p>
    </form>
  );
}
