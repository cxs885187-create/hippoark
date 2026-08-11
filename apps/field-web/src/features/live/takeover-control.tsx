import type { LiveConsoleState } from "./event-stream.ts";

export function TakeoverControl({
  agentSpeechBlocked,
  disabled,
  onTakeover,
  takeover,
}: Readonly<{
  agentSpeechBlocked: boolean;
  disabled?: boolean;
  onTakeover: () => void;
  takeover: LiveConsoleState["takeover"];
}>) {
  return (
    <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
      <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">TAKEOVER</p>
      <div className="mt-3 flex flex-wrap items-end justify-between gap-4">
        <div>
          <h2 className="text-3xl font-black tracking-[-0.04em]">人工接管</h2>
          <p className="mt-2 text-sm leading-6 text-[var(--muted)]">
            点击后先取消 Agent 待发话术，再将发言控制权切换给研究员。
          </p>
        </div>
        <button
          className="rounded-full bg-[var(--accent)] px-6 py-3 text-sm font-semibold text-white disabled:cursor-not-allowed disabled:opacity-45"
          disabled={disabled || takeover.status !== "idle"}
          onClick={onTakeover}
          type="button"
        >
          接管对话
        </button>
      </div>

      <div className="mt-5 grid gap-2 rounded-2xl border border-[var(--line)] bg-[var(--accent-soft)] p-4" role="status">
        <p className="text-xl font-black">{takeover.label}</p>
        {agentSpeechBlocked ? <p className="text-sm text-[var(--accent)]">Agent 待发话术已阻断</p> : null}
      </div>
    </section>
  );
}
