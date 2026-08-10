"use client";

import type { ConsentConfirmation } from "../consent/consent-wizard-model.ts";
import type { ResearchCondition } from "./research-condition-model.ts";
import { evaluateLaunchGate, PreflightCheckId, PreflightStatus } from "./session-launcher-model.ts";

export function SessionLauncher({
  checks,
  condition,
  consentConfirmation,
  subjectId,
}: {
  checks: Record<PreflightCheckId, PreflightStatus>;
  condition: ResearchCondition | null;
  consentConfirmation: ConsentConfirmation | null;
  subjectId: string;
}) {
  const result = evaluateLaunchGate({ checks, condition, consentConfirmation, subjectId });

  return (
    <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-6 shadow-sm">
      <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">LAUNCH</p>
      <h2 className="mt-3 text-2xl font-black tracking-[-0.03em]">访谈启动</h2>
      <p className="mt-3 text-sm leading-7 text-[var(--muted)]">
        未确认必需授权或硬门禁失败时不得开始真实采集；可降级项失败时明确进入人工模式。
      </p>
      <div className="mt-5 rounded-2xl bg-white px-4 py-4">
        <p className="font-semibold">当前状态：{result.mode === "ready" ? "可启动" : result.mode === "manual_degraded" ? "人工降级可启动" : "禁止启动"}</p>
        {result.blockers.length > 0 ? (
          <ul className="mt-3 grid gap-2 text-sm text-[var(--muted)]">
            {result.blockers.map((blocker) => (
              <li key={blocker}>· {blocker}</li>
            ))}
          </ul>
        ) : null}
        {result.degradationReasons.length > 0 ? (
          <ul className="mt-3 grid gap-2 text-sm text-[var(--muted)]">
            {result.degradationReasons.map((reason) => (
              <li key={reason}>· 降级原因：{reason}</li>
            ))}
          </ul>
        ) : null}
      </div>
      <button
        className="mt-5 rounded-full bg-[var(--accent)] px-5 py-3 text-sm font-semibold text-white disabled:cursor-not-allowed disabled:opacity-50"
        disabled={!result.canLaunch}
        type="button"
      >
        创建访谈会话
      </button>
    </section>
  );
}
