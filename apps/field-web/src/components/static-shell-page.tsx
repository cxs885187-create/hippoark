import { AppFrame } from "@/components/app-frame";

type StaticShellPageProps = {
  title: string;
  eyebrow: string;
  description: string;
  primaryAction?: string;
};

export function StaticShellPage({ title, eyebrow, description, primaryAction }: StaticShellPageProps) {
  return (
    <AppFrame>
      <main className="mx-auto max-w-7xl px-5 py-10 md:px-8 md:py-14">
        <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-7 shadow-sm md:p-10">
          <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">{eyebrow}</p>
          <h1 className="mt-4 max-w-3xl text-4xl font-black tracking-[-0.04em] md:text-6xl">{title}</h1>
          <p className="mt-5 max-w-3xl text-lg leading-8 text-[var(--muted)]">{description}</p>
          {primaryAction ? (
            <button className="mt-8 rounded-full bg-[var(--accent)] px-5 py-3 text-sm font-semibold text-white">
              {primaryAction}
            </button>
          ) : null}
        </section>
      </main>
    </AppFrame>
  );
}
