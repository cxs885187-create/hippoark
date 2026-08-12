"use client";

import { useState } from "react";

import { fieldRequest } from "@/lib/request";

import type { ConsentConfirmation } from "../consent/consent-wizard-model.ts";
import type { ResearchCondition } from "./research-condition-model.ts";
import {
  buildSessionLaunchPlan,
  evaluateLaunchGate,
  PreflightCheckId,
  PreflightStatus,
  type SessionLaunchPlan,
} from "./session-launcher-model.ts";

type PairingCodeResponse = {
  pairing_code: string;
};

type CreatedSession = SessionLaunchPlan & {
  launchKey: string;
  pairingCode: string;
};

type CreationError = {
  launchKey: string;
  message: string;
};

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
  const launchKey = buildLaunchKey({ condition, consentConfirmation, subjectId });
  const [createdSession, setCreatedSession] = useState<CreatedSession | null>(null);
  const [creationStatus, setCreationStatus] = useState<"idle" | "creating">("idle");
  const [creationError, setCreationError] = useState<CreationError | null>(null);
  const visibleCreatedSession = createdSession?.launchKey === launchKey ? createdSession : null;
  const visibleCreationError = creationError?.launchKey === launchKey ? creationError.message : null;

  async function createInterviewSession() {
    if (!result.canLaunch || !consentConfirmation || !condition || creationStatus === "creating") {
      return;
    }

    const plan = buildSessionLaunchPlan({ condition, consentConfirmation, subjectId });
    const requestLaunchKey = launchKey;
    setCreationStatus("creating");
    setCreationError(null);

    try {
      const response = await fieldRequest<PairingCodeResponse>(plan.pairingCodePath, {
        body: JSON.stringify({ ...plan.pairingRequest, launch_mode: result.mode }),
        method: "POST",
        requestId: `launch-${plan.sessionId}`,
      });
      setCreatedSession({ ...plan, launchKey: requestLaunchKey, pairingCode: response.pairing_code });
    } catch (error) {
      setCreationError({
        launchKey: requestLaunchKey,
        message: error instanceof Error ? error.message : "创建访谈会话失败",
      });
    } finally {
      setCreationStatus("idle");
    }
  }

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
        disabled={!result.canLaunch || creationStatus === "creating"}
        onClick={() => void createInterviewSession()}
        type="button"
      >
        {creationStatus === "creating" ? "正在创建访谈会话" : "创建访谈会话"}
      </button>
      {visibleCreationError ? (
        <p className="mt-4 rounded-2xl border border-[var(--warning)] bg-white px-4 py-3 text-sm text-[var(--warning)]" role="alert">
          创建失败：{visibleCreationError}
        </p>
      ) : null}
      {visibleCreatedSession ? (
        <div className="mt-5 rounded-2xl border border-[var(--line)] bg-[var(--accent-soft)] px-4 py-4" role="status">
          <p className="font-black">访谈会话已创建</p>
          <p className="mt-2 text-sm text-[var(--muted)]">Session：{visibleCreatedSession.sessionId}</p>
          <p className="mt-1 text-sm text-[var(--muted)]">老人端配对码：{visibleCreatedSession.pairingCode}</p>
          <div className="mt-4 flex flex-wrap gap-3">
            <a className="rounded-full bg-[var(--accent)] px-4 py-2 text-sm font-semibold text-white" href={visibleCreatedSession.elderUrl}>
              打开老人端
            </a>
            <a className="rounded-full border border-[var(--line)] bg-white px-4 py-2 text-sm font-semibold" href={visibleCreatedSession.liveUrl}>
              打开实时控制台
            </a>
          </div>
        </div>
      ) : null}
    </section>
  );
}

function buildLaunchKey({
  condition,
  consentConfirmation,
  subjectId,
}: {
  condition: ResearchCondition | null;
  consentConfirmation: ConsentConfirmation | null;
  subjectId: string;
}) {
  return [subjectId, consentConfirmation?.consentVersion ?? "consent:none", condition?.conditionVersion ?? "condition:none"].join("|");
}
