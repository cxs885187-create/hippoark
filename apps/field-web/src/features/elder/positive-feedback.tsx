export type PositiveFeedbackEvent = {
  id: string;
  message: string;
  occurredAt: string;
  policyVersion: string;
  source: "agent" | "researcher";
};

type PositiveFeedbackProps = {
  event?: PositiveFeedbackEvent | null;
};

export function PositiveFeedback({ event }: PositiveFeedbackProps) {
  if (!event) {
    return (
      <aside className="rounded-3xl border border-[var(--line)] bg-white p-5 text-xl leading-8 shadow-sm" role="note">
        <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">RESEARCHER WORDING</p>
        <p className="mt-3 font-semibold">我们慢慢聊，想停随时点“停止访谈”。</p>
      </aside>
    );
  }

  return (
    <aside className="rounded-3xl border border-[var(--line)] bg-white p-5 text-xl leading-8 shadow-sm" role="note">
      <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">POSITIVE FEEDBACK</p>
      <p className="mt-3 font-semibold">{event.message}</p>
      <p className="mt-4 text-sm leading-6 text-[var(--muted)]">
        反馈事件 {event.id} · {event.source === "agent" ? "受监督 Agent" : "研究员"} · 策略 {event.policyVersion} ·{" "}
        {event.occurredAt}
      </p>
    </aside>
  );
}
