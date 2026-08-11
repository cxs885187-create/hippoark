export const WAITING_CONFIRMATION_LABEL = "等待确认";
export const TAKEOVER_ACTIVE_LABEL = "研究员正在接管";

export type ConnectionStatus = "online" | "offline" | "reconnecting";
export type PromptSafetyStatus = "pending" | "passed" | "blocked";
export type PromptStatus = "pending" | "approved" | "rejected" | "blocked" | "switching_topic" | "stopped";
export type TakeoverStatus = "idle" | "requesting" | "active";
export type OperationStatus = "waiting_confirmation" | "confirmed" | "failed";
export type HealthStatus = "ok" | "warning" | "offline";

export type CandidatePrompt = {
  decisionId: string;
  prompt: string;
  reason: string;
  safety: PromptSafetyStatus;
  status: PromptStatus;
  supersedesDecisionId?: string;
};

export type TraceEvent = {
  seq: number;
  time: string;
  kind: "plan" | "tool" | "safety";
  title: string;
  summary: string;
};

export type LiveCommand =
  | { type: "cancelPendingPrompt"; sessionId: string }
  | { type: "startTakeover"; sessionId: string }
  | { type: "approvePrompt"; sessionId: string; decisionId: string; prompt: string }
  | { type: "rejectPrompt"; sessionId: string; decisionId: string }
  | { type: "switchTopic"; sessionId: string; decisionId: string }
  | { type: "stopPrompt"; sessionId: string; decisionId: string };

export type PendingOperation = {
  operationId: string;
  action: LiveCommand["type"];
  status: OperationStatus;
  label: typeof WAITING_CONFIRMATION_LABEL | "已确认" | "失败";
};

export type SystemHealth = {
  recording: HealthStatus;
  disk: HealthStatus;
  transcription: HealthStatus;
  consent: HealthStatus;
  safety: HealthStatus;
  model: HealthStatus;
  network: HealthStatus;
};

export type LiveConsoleState = {
  sessionId: string;
  lastEventSeq: number;
  connection: {
    status: ConnectionStatus;
    message: string;
  };
  recording: string;
  disk: string;
  transcriptionState: string;
  transcription: string;
  agentGoal: string;
  recalledMemory: string;
  consent: string;
  safety: string;
  modelState: string;
  networkState: string;
  health: SystemHealth;
  candidatePrompt: CandidatePrompt | null;
  takeover: {
    status: TakeoverStatus;
    label: "待命" | "请求接管中" | typeof TAKEOVER_ACTIVE_LABEL;
  };
  agentSpeechBlocked: boolean;
  operations: PendingOperation[];
  trace: TraceEvent[];
};

export type LiveEvent =
  | { seq: number; type: "takeover.started"; sessionId: string; operationId: string }
  | { seq: number; type: "prompt.safety_passed"; decisionId: string }
  | { seq: number; type: "prompt.safety_blocked"; decisionId: string; reason: string }
  | { seq: number; type: "operation.confirmed"; operationId: string }
  | { seq: number; type: "operation.failed"; operationId: string; reason: string }
  | { seq: number; type: "trace.append"; event: Omit<TraceEvent, "seq"> }
  | { seq: number; type: "connection.online"; message?: string };

const defaultHealth: SystemHealth = {
  recording: "ok",
  disk: "ok",
  transcription: "ok",
  consent: "ok",
  safety: "ok",
  model: "ok",
  network: "ok",
};

export function createLiveConsoleState(overrides: Partial<LiveConsoleState> = {}): LiveConsoleState {
  const candidatePrompt = overrides.candidatePrompt ?? {
    decisionId: "decision-a",
    prompt: "请继续讲讲这个演示话题里最清楚的一幕。",
    reason: "Synthetic Memory 召回到一个无个人身份的生活场景，可作为开放式追问。",
    safety: "passed",
    status: "pending",
  };

  return {
    sessionId: overrides.sessionId ?? "session-a",
    lastEventSeq: overrides.lastEventSeq ?? 8,
    connection: overrides.connection ?? { status: "online", message: "SSE 在线" },
    recording: overrides.recording ?? "录音中 · 本地缓存正常",
    disk: overrides.disk ?? "磁盘余量 72%",
    transcriptionState: overrides.transcriptionState ?? "实时转录正常",
    transcription: overrides.transcription ?? "Synthetic transcript: participant describes a demo courtyard and radio.",
    agentGoal: overrides.agentGoal ?? "保持开放式追问，等待研究员批准下一句候选话术。",
    recalledMemory: overrides.recalledMemory ?? "Synthetic Memory M-104: demo courtyard, no identifying details.",
    consent: overrides.consent ?? "已确认：录音、转录、Memory 召回",
    safety: overrides.safety ?? "Safety Gate 最近一次通过",
    modelState: overrides.modelState ?? "本地模型可用",
    networkState: overrides.networkState ?? "网络在线",
    health: overrides.health ?? defaultHealth,
    candidatePrompt,
    takeover: overrides.takeover ?? { status: "idle", label: "待命" },
    agentSpeechBlocked: overrides.agentSpeechBlocked ?? false,
    operations: overrides.operations ?? [],
    trace:
      overrides.trace ??
      [
        {
          seq: 6,
          time: "10:02",
          kind: "plan",
          title: "计划摘要",
          summary: "等待研究员批准一个开放式追问；不展示隐藏推理。",
        },
        {
          seq: 7,
          time: "10:03",
          kind: "tool",
          title: "Memory search",
          summary: "召回 1 条 synthetic memory，证据边界已记录。",
        },
        {
          seq: 8,
          time: "10:04",
          kind: "safety",
          title: "Safety Gate",
          summary: "候选话术通过低风险检查。",
        },
      ],
  };
}

export function beginTakeover(
  state: LiveConsoleState,
  operationId = createOperationId("takeover", state.operations),
): { state: LiveConsoleState; commands: LiveCommand[] } {
  return {
    state: {
      ...state,
      takeover: { status: "requesting", label: "请求接管中" },
      agentSpeechBlocked: true,
      operations: [pendingOperation(operationId, "startTakeover"), ...state.operations],
    },
    commands: [
      { type: "cancelPendingPrompt", sessionId: state.sessionId },
      { type: "startTakeover", sessionId: state.sessionId },
    ],
  };
}

export function editCandidatePrompt(
  state: LiveConsoleState,
  edit: { nextDecisionId: string; prompt: string; reason: string },
): LiveConsoleState {
  if (!state.candidatePrompt) {
    throw new Error("no candidate prompt to edit");
  }

  return {
    ...state,
    safety: "Safety Gate 等待重新检查",
    health: { ...state.health, safety: "warning" },
    candidatePrompt: {
      decisionId: edit.nextDecisionId,
      prompt: edit.prompt,
      reason: edit.reason,
      safety: "pending",
      status: "pending",
      supersedesDecisionId: state.candidatePrompt.decisionId,
    },
  };
}

export function requestPromptApproval(
  state: LiveConsoleState,
  request: { decisionId: string; operationId?: string },
): { state: LiveConsoleState; commands: LiveCommand[] } {
  const prompt = requireCurrentPrompt(state, request.decisionId);
  if (prompt.safety !== "passed") {
    throw new Error("safety gate has not passed for this prompt");
  }

  const operationId = request.operationId ?? createOperationId("approve", state.operations);
  return {
    state: {
      ...state,
      operations: [pendingOperation(operationId, "approvePrompt"), ...state.operations],
    },
    commands: [{ type: "approvePrompt", sessionId: state.sessionId, decisionId: prompt.decisionId, prompt: prompt.prompt }],
  };
}

export function requestPromptRejection(
  state: LiveConsoleState,
  request: { decisionId: string; operationId?: string },
): { state: LiveConsoleState; commands: LiveCommand[] } {
  const prompt = requireCurrentPrompt(state, request.decisionId);
  const operationId = request.operationId ?? createOperationId("reject", state.operations);
  return {
    state: { ...state, operations: [pendingOperation(operationId, "rejectPrompt"), ...state.operations] },
    commands: [{ type: "rejectPrompt", sessionId: state.sessionId, decisionId: prompt.decisionId }],
  };
}

export function requestTopicSwitch(
  state: LiveConsoleState,
  request: { decisionId: string; operationId?: string },
): { state: LiveConsoleState; commands: LiveCommand[] } {
  const prompt = requireCurrentPrompt(state, request.decisionId);
  const operationId = request.operationId ?? createOperationId("switch-topic", state.operations);
  return {
    state: { ...state, operations: [pendingOperation(operationId, "switchTopic"), ...state.operations] },
    commands: [{ type: "switchTopic", sessionId: state.sessionId, decisionId: prompt.decisionId }],
  };
}

export function requestPromptStop(
  state: LiveConsoleState,
  request: { decisionId: string; operationId?: string },
): { state: LiveConsoleState; commands: LiveCommand[] } {
  const prompt = requireCurrentPrompt(state, request.decisionId);
  const operationId = request.operationId ?? createOperationId("stop", state.operations);
  return {
    state: { ...state, operations: [pendingOperation(operationId, "stopPrompt"), ...state.operations] },
    commands: [{ type: "stopPrompt", sessionId: state.sessionId, decisionId: prompt.decisionId }],
  };
}

export function applyLiveEvent(state: LiveConsoleState, event: LiveEvent): LiveConsoleState {
  if (event.seq <= state.lastEventSeq) {
    return state;
  }

  if (event.type === "takeover.started") {
    return {
      ...state,
      lastEventSeq: event.seq,
      takeover: { status: "active", label: TAKEOVER_ACTIVE_LABEL },
      agentSpeechBlocked: true,
      candidatePrompt: state.candidatePrompt ? { ...state.candidatePrompt, status: "blocked" } : null,
      operations: confirmOperation(state.operations, event.operationId),
      trace: appendTrace(state, {
        seq: event.seq,
        time: "now",
        kind: "tool",
        title: "人工接管",
        summary: "已取消待发送候选话术，发言权切换给研究员。",
      }),
    };
  }

  if (event.type === "prompt.safety_passed") {
    if (state.candidatePrompt?.decisionId !== event.decisionId) {
      return { ...state, lastEventSeq: event.seq };
    }

    return {
      ...state,
      lastEventSeq: event.seq,
      safety: "Safety Gate 最近一次通过",
      health: { ...state.health, safety: "ok" },
      candidatePrompt: { ...state.candidatePrompt, safety: "passed" },
      trace: appendTrace(state, {
        seq: event.seq,
        time: "now",
        kind: "safety",
        title: "Safety Gate",
        summary: "编辑后的候选话术已重新通过安全检查。",
      }),
    };
  }

  if (event.type === "prompt.safety_blocked") {
    if (state.candidatePrompt?.decisionId !== event.decisionId) {
      return { ...state, lastEventSeq: event.seq };
    }

    return {
      ...state,
      lastEventSeq: event.seq,
      safety: "Safety Gate 阻止候选话术",
      health: { ...state.health, safety: "warning" },
      candidatePrompt: { ...state.candidatePrompt, safety: "blocked", status: "blocked", reason: event.reason },
      trace: appendTrace(state, {
        seq: event.seq,
        time: "now",
        kind: "safety",
        title: "Safety Gate",
        summary: "候选话术被阻止，需研究员修改或停止。",
      }),
    };
  }

  if (event.type === "operation.confirmed") {
    const confirmedOperation = state.operations.find((operation) => operation.operationId === event.operationId);

    return {
      ...state,
      lastEventSeq: event.seq,
      operations: confirmOperation(state.operations, event.operationId),
      candidatePrompt: applyConfirmedPromptOperation(state.candidatePrompt, confirmedOperation?.action),
    };
  }

  if (event.type === "operation.failed") {
    return {
      ...state,
      lastEventSeq: event.seq,
      operations: state.operations.map((operation) =>
        operation.operationId === event.operationId ? { ...operation, status: "failed", label: "失败" } : operation,
      ),
      trace: appendTrace(state, {
        seq: event.seq,
        time: "now",
        kind: "tool",
        title: "操作失败",
        summary: event.reason,
      }),
    };
  }

  if (event.type === "trace.append") {
    return {
      ...state,
      lastEventSeq: event.seq,
      trace: appendTrace(state, { ...event.event, seq: event.seq }),
    };
  }

  return {
    ...state,
    lastEventSeq: event.seq,
    connection: { status: "online", message: event.message ?? "SSE 在线" },
    networkState: "网络在线",
    health: { ...state.health, network: "ok" },
  };
}

export function markSseDisconnected(state: LiveConsoleState, reason = "SSE 断开，保留当前界面"): LiveConsoleState {
  return {
    ...state,
    connection: { status: "offline", message: reason },
    networkState: "网络离线 · 保留当前界面",
    health: { ...state.health, network: "offline" },
  };
}

export function markSseReconnecting(state: LiveConsoleState): LiveConsoleState {
  return {
    ...state,
    connection: { status: "reconnecting", message: `重连将从事件序号 ${state.lastEventSeq} 之后继续` },
    networkState: "网络恢复 · 等待事件补齐",
    health: { ...state.health, network: "warning" },
  };
}

export function reconnectRequestFromState(state: LiveConsoleState): { sessionId: string; afterSeq: number } {
  return { sessionId: state.sessionId, afterSeq: state.lastEventSeq };
}

function requireCurrentPrompt(state: LiveConsoleState, decisionId: string): CandidatePrompt {
  if (!state.candidatePrompt) {
    throw new Error("no candidate prompt");
  }

  if (state.candidatePrompt.decisionId !== decisionId) {
    throw new Error("stale prompt decision");
  }

  return state.candidatePrompt;
}

function pendingOperation(operationId: string, action: LiveCommand["type"]): PendingOperation {
  return { operationId, action, status: "waiting_confirmation", label: WAITING_CONFIRMATION_LABEL };
}

function confirmOperation(operations: PendingOperation[], operationId: string): PendingOperation[] {
  return operations.map((operation) =>
    operation.operationId === operationId ? { ...operation, status: "confirmed", label: "已确认" } : operation,
  );
}

function applyConfirmedPromptOperation(
  candidatePrompt: CandidatePrompt | null,
  action: LiveCommand["type"] | undefined,
): CandidatePrompt | null {
  if (!candidatePrompt) {
    return null;
  }

  if (action === "approvePrompt") {
    return { ...candidatePrompt, status: "approved" };
  }

  if (action === "rejectPrompt") {
    return { ...candidatePrompt, status: "rejected" };
  }

  if (action === "switchTopic") {
    return { ...candidatePrompt, status: "switching_topic" };
  }

  if (action === "stopPrompt") {
    return { ...candidatePrompt, status: "stopped" };
  }

  return candidatePrompt;
}

function createOperationId(prefix: string, operations: PendingOperation[]): string {
  return `${prefix}-${operations.length + 1}`;
}

function appendTrace(state: LiveConsoleState, event: TraceEvent): TraceEvent[] {
  return [...state.trace, event].sort((left, right) => left.seq - right.seq);
}
