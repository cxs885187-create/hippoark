"use client";

import { useEffect, useMemo, useRef, useState } from "react";

import { AgentTrace } from "./agent-trace";
import {
  applyLiveEvent,
  beginTakeover,
  createLiveConsoleState,
  editCandidatePrompt,
  LiveCommand,
  LiveConsoleState,
  markSseDisconnected,
  markSseReconnecting,
  requestPromptApproval,
  requestPromptRejection,
  requestPromptStop,
  requestTopicSwitch,
} from "./event-stream.ts";
import { PromptApproval } from "./prompt-approval";
import { SessionSummaryPanel } from "./session-summary";
import { SystemHealth } from "./system-health";
import { TakeoverControl } from "./takeover-control";

export type PromptSafetyCheckResult = {
  ok: boolean;
  reason?: string;
};

export type LiveConsoleApi = {
  approvePrompt(command: Extract<LiveCommand, { type: "approvePrompt" }>): Promise<void>;
  cancelPendingPrompt(sessionId: string): Promise<void>;
  checkPromptSafety(sessionId: string, decisionId: string, prompt: string): Promise<PromptSafetyCheckResult>;
  reconnect(sessionId: string, afterSeq: number): Promise<void>;
  rejectPrompt(command: Extract<LiveCommand, { type: "rejectPrompt" }>): Promise<void>;
  startTakeover(sessionId: string): Promise<void>;
  stopPrompt(command: Extract<LiveCommand, { type: "stopPrompt" }>): Promise<void>;
  switchTopic(command: Extract<LiveCommand, { type: "switchTopic" }>): Promise<void>;
};

export function LiveConsole({
  api,
  initialState,
  sessionId = "session-a",
}: Readonly<{
  api?: LiveConsoleApi;
  initialState?: LiveConsoleState;
  sessionId?: string;
}>) {
  const liveApi = useMemo(() => api ?? createDemoLiveConsoleApi(), [api]);
  const [state, setState] = useState(() => initialState ?? createLiveConsoleState({ sessionId }));
  const operationCounter = useRef(0);
  const isBusy = state.operations.some((operation) => operation.status === "waiting_confirmation");

  useEffect(() => {
    function handleOffline() {
      setState((current) => markSseDisconnected(current));
    }

    function handleOnline() {
      setState((current) => {
        const reconnecting = markSseReconnecting(current);
        void liveApi.reconnect(reconnecting.sessionId, reconnecting.lastEventSeq).then(() => {
          setState((latest) =>
            applyLiveEvent(latest, {
              seq: latest.lastEventSeq + 1,
              type: "connection.online",
              message: "SSE 已重连",
            }),
          );
        });
        return reconnecting;
      });
    }

    window.addEventListener("offline", handleOffline);
    window.addEventListener("online", handleOnline);

    return () => {
      window.removeEventListener("offline", handleOffline);
      window.removeEventListener("online", handleOnline);
    };
  }, [liveApi]);

  async function handleTakeover() {
    const operationId = nextOperationId("takeover");
    const result = beginTakeover(state, operationId);
    setState(result.state);

    try {
      await liveApi.cancelPendingPrompt(state.sessionId);
      await liveApi.startTakeover(state.sessionId);
      setState((current) =>
        applyLiveEvent(current, {
          seq: current.lastEventSeq + 1,
          type: "takeover.started",
          sessionId: current.sessionId,
          operationId,
        }),
      );
    } catch (error) {
      applyOperationFailure(operationId, error);
    }
  }

  async function handleApprovePrompt() {
    const candidate = state.candidatePrompt;
    if (!candidate) {
      return;
    }

    const operationId = nextOperationId("approve");
    const result = requestPromptApproval(state, { decisionId: candidate.decisionId, operationId });
    const command = result.commands[0] as Extract<LiveCommand, { type: "approvePrompt" }>;
    setState(result.state);

    try {
      await liveApi.approvePrompt(command);
      confirmOperation(operationId);
    } catch (error) {
      applyOperationFailure(operationId, error);
    }
  }

  async function handleRejectPrompt() {
    const candidate = state.candidatePrompt;
    if (!candidate) {
      return;
    }

    const operationId = nextOperationId("reject");
    const result = requestPromptRejection(state, { decisionId: candidate.decisionId, operationId });
    const command = result.commands[0] as Extract<LiveCommand, { type: "rejectPrompt" }>;
    setState(result.state);

    try {
      await liveApi.rejectPrompt(command);
      confirmOperation(operationId);
    } catch (error) {
      applyOperationFailure(operationId, error);
    }
  }

  async function handleSwitchTopic() {
    const candidate = state.candidatePrompt;
    if (!candidate) {
      return;
    }

    const operationId = nextOperationId("switch-topic");
    const result = requestTopicSwitch(state, { decisionId: candidate.decisionId, operationId });
    const command = result.commands[0] as Extract<LiveCommand, { type: "switchTopic" }>;
    setState(result.state);

    try {
      await liveApi.switchTopic(command);
      confirmOperation(operationId);
    } catch (error) {
      applyOperationFailure(operationId, error);
    }
  }

  async function handleStopPrompt() {
    const candidate = state.candidatePrompt;
    if (!candidate) {
      return;
    }

    const operationId = nextOperationId("stop");
    const result = requestPromptStop(state, { decisionId: candidate.decisionId, operationId });
    const command = result.commands[0] as Extract<LiveCommand, { type: "stopPrompt" }>;
    setState(result.state);

    try {
      await liveApi.stopPrompt(command);
      confirmOperation(operationId);
    } catch (error) {
      applyOperationFailure(operationId, error);
    }
  }

  async function handleEditPrompt(nextPrompt: string) {
    const candidate = state.candidatePrompt;
    if (!candidate) {
      return;
    }

    const nextDecisionId = `${candidate.decisionId}-edit-${nextOperationId("decision")}`;
    const edited = editCandidatePrompt(state, {
      nextDecisionId,
      prompt: nextPrompt,
      reason: "研究员编辑后，必须重新通过 Safety Gate 才能发送。",
    });
    setState(edited);

    const safety = await liveApi.checkPromptSafety(state.sessionId, nextDecisionId, nextPrompt);
    setState((current) =>
      applyLiveEvent(
        current,
        safety.ok
          ? { seq: current.lastEventSeq + 1, type: "prompt.safety_passed", decisionId: nextDecisionId }
          : {
              seq: current.lastEventSeq + 1,
              type: "prompt.safety_blocked",
              decisionId: nextDecisionId,
              reason: safety.reason ?? "Safety Gate 阻止了编辑后的话术。",
            },
      ),
    );
  }

  function nextOperationId(prefix: string) {
    operationCounter.current += 1;
    return `${prefix}-${operationCounter.current}`;
  }

  function confirmOperation(operationId: string) {
    setState((current) =>
      applyLiveEvent(current, {
        seq: current.lastEventSeq + 1,
        type: "operation.confirmed",
        operationId,
      }),
    );
  }

  function applyOperationFailure(operationId: string, error: unknown) {
    setState((current) =>
      applyLiveEvent(current, {
        seq: current.lastEventSeq + 1,
        type: "operation.failed",
        operationId,
        reason: error instanceof Error ? error.message : "操作失败",
      }),
    );
  }

  return (
    <main className="mx-auto grid max-w-7xl gap-5 px-5 py-6 md:px-8 md:py-10">
      <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-8">
        <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">LIVE CONTROL</p>
        <div className="mt-4 grid gap-4 md:grid-cols-[1fr_auto] md:items-end">
          <div>
            <h1 className="text-4xl font-black tracking-[-0.05em] md:text-6xl">研究员实时访谈控制台</h1>
            <p className="mt-4 max-w-3xl text-base leading-7 text-[var(--muted)]">
              统一查看采集状态、Agent 目标、Memory 召回、候选话术、Consent/Safety 和网络模型健康；
              所有发言都必须由研究员批准或接管。
            </p>
          </div>
          <div className="rounded-2xl border border-[var(--line)] bg-[var(--accent-soft)] px-5 py-4">
            <p className="font-data text-xs tracking-[0.12em] text-[var(--accent)]">SESSION</p>
            <p className="mt-1 text-lg font-black">{state.sessionId}</p>
          </div>
        </div>
      </section>

      <div className="grid gap-5 lg:grid-cols-[minmax(0,1.1fr)_minmax(360px,0.9fr)]">
        <div className="grid gap-5">
          <TakeoverControl
            agentSpeechBlocked={state.agentSpeechBlocked}
            disabled={isBusy}
            onTakeover={() => void handleTakeover()}
            takeover={state.takeover}
          />
          <PromptApproval
            busy={isBusy}
            onApprove={() => void handleApprovePrompt()}
            onEdit={(prompt) => void handleEditPrompt(prompt)}
            onReject={() => void handleRejectPrompt()}
            onStop={() => void handleStopPrompt()}
            onSwitchTopic={() => void handleSwitchTopic()}
            prompt={state.candidatePrompt}
          />
        </div>

        <div className="grid gap-5">
          <SessionSummaryPanel sessionId={state.sessionId} />
          <SystemHealth state={state} />
        </div>
      </div>

      <div className="grid gap-5 lg:grid-cols-[minmax(0,0.9fr)_minmax(0,1.1fr)]">
        <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
          <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">LIVE TRANSCRIPT</p>
          <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">实时转录</h2>
          <p className="mt-4 rounded-2xl border border-[var(--line)] bg-white/70 p-4 text-sm leading-7 text-[var(--muted)]">
            {state.transcription}
          </p>
          <div className="mt-4 rounded-2xl border border-[var(--line)] bg-white/70 p-4">
            <p className="text-sm font-semibold">Agent 当前目标</p>
            <p className="mt-2 text-sm leading-6 text-[var(--muted)]">{state.agentGoal}</p>
          </div>
          <div className="mt-4 rounded-2xl border border-[var(--line)] bg-white/70 p-4">
            <p className="text-sm font-semibold">召回 Memory</p>
            <p className="mt-2 text-sm leading-6 text-[var(--muted)]">{state.recalledMemory}</p>
          </div>
        </section>

        <AgentTrace trace={state.trace} />
      </div>
    </main>
  );
}

function createDemoLiveConsoleApi(): LiveConsoleApi {
  return {
    async approvePrompt() {
      await delay(120);
    },
    async cancelPendingPrompt() {
      await delay(80);
    },
    async checkPromptSafety(_sessionId, _decisionId, prompt) {
      await delay(120);
      return prompt.trim().length > 0
        ? { ok: true }
        : { ok: false, reason: "候选话术不能为空，Safety Gate 已阻止。" };
    },
    async reconnect() {
      await delay(120);
    },
    async rejectPrompt() {
      await delay(120);
    },
    async startTakeover() {
      await delay(500);
    },
    async stopPrompt() {
      await delay(120);
    },
    async switchTopic() {
      await delay(120);
    },
  };
}

function delay(ms: number) {
  return new Promise<void>((resolve) => {
    window.setTimeout(resolve, ms);
  });
}
