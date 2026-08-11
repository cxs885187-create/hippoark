import { reconnectRequestFromState } from "./event-stream.ts";
import type { HealthStatus, LiveConsoleState, PendingOperation } from "./event-stream.ts";

const healthLabels: Record<HealthStatus, string> = {
  offline: "离线",
  ok: "正常",
  warning: "注意",
};

const operationLabels: Record<PendingOperation["action"], string> = {
  approvePrompt: "批准候选话术",
  cancelPendingPrompt: "取消待发话术",
  rejectPrompt: "拒绝候选话术",
  startTakeover: "人工接管",
  stopPrompt: "停止话术",
  switchTopic: "换个话题",
};

export function SystemHealth({ state }: Readonly<{ state: LiveConsoleState }>) {
  const reconnect = reconnectRequestFromState(state);
  const rows = [
    { label: "录音", status: state.health.recording, value: state.recording },
    { label: "磁盘", status: state.health.disk, value: state.disk },
    { label: "转录", status: state.health.transcription, value: state.transcriptionState },
    { label: "Consent", status: state.health.consent, value: state.consent },
    { label: "Safety", status: state.health.safety, value: state.safety },
    { label: "模型", status: state.health.model, value: state.modelState },
    { label: "网络", status: state.health.network, value: state.networkState },
  ];

  return (
    <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">SYSTEM HEALTH</p>
          <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">固定信息区</h2>
        </div>
        <span className="rounded-full border border-[var(--line)] px-3 py-1 text-xs">{state.connection.message}</span>
      </div>

      <dl className="mt-5 grid gap-3 md:grid-cols-2">
        {rows.map((row) => (
          <div key={row.label} className="rounded-2xl border border-[var(--line)] bg-white/70 p-4">
            <dt className="flex items-center justify-between gap-2 text-sm font-semibold">
              <span>{row.label}</span>
              <span className="rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-xs text-[var(--accent)]">
                {healthLabels[row.status]}
              </span>
            </dt>
            <dd className="mt-2 text-sm leading-6 text-[var(--muted)]">{row.value}</dd>
          </div>
        ))}
      </dl>

      <div className="mt-5 rounded-2xl border border-[var(--line)] bg-white/70 p-4">
        <p className="text-sm font-semibold">重连游标</p>
        <p className="mt-1 text-sm text-[var(--muted)]">
          重连将从事件序号 {reconnect.afterSeq} 之后继续，session 为 {reconnect.sessionId}。
        </p>
      </div>

      <div className="mt-5 rounded-2xl border border-[var(--line)] bg-white/70 p-4">
        <p className="text-sm font-semibold">待确认操作</p>
        {state.operations.length > 0 ? (
          <ul className="mt-2 grid gap-2 text-sm text-[var(--muted)]">
            {state.operations.map((operation) => (
              <li key={operation.operationId} className="flex flex-wrap justify-between gap-2">
                <span>{operationLabels[operation.action]}</span>
                <span>{operation.label}</span>
              </li>
            ))}
          </ul>
        ) : (
          <p className="mt-2 text-sm text-[var(--muted)]">暂无待确认操作。</p>
        )}
      </div>
    </section>
  );
}
