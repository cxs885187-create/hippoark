import type { TraceEvent } from "./event-stream.ts";

export function AgentTrace({ trace }: Readonly<{ trace: TraceEvent[] }>) {
  const events = [...trace].sort((left, right) => left.seq - right.seq);

  return (
    <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
      <div className="flex items-center justify-between gap-3">
        <div>
          <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">AGENT TRACE</p>
          <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">可审计轨迹</h2>
        </div>
        <span className="rounded-full bg-[var(--accent-soft)] px-3 py-1 text-xs text-[var(--accent)]">无隐藏推理</span>
      </div>

      <ol className="mt-5 grid gap-3">
        {events.map((event) => (
          <li key={`${event.seq}-${event.title}`} className="rounded-2xl border border-[var(--line)] bg-white/70 p-4">
            <div className="flex flex-wrap items-center gap-2 text-xs text-[var(--muted)]">
              <span className="font-data">#{event.seq}</span>
              <span>{event.time}</span>
              <span className="rounded-full border border-[var(--line)] px-2 py-0.5">{event.kind}</span>
            </div>
            <p className="mt-2 font-semibold">{event.title}</p>
            <p className="mt-1 text-sm leading-6 text-[var(--muted)]">{event.summary}</p>
          </li>
        ))}
      </ol>
    </section>
  );
}
