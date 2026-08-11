import { AppFrame } from "@/components/app-frame";
import { AssetReview } from "@/features/assets/asset-review";
import { ResearcherSessionGate } from "@/features/auth/researcher-session-gate";
import { PersonalTrend } from "@/features/analysis/personal-trend";

export default function SubjectAnalysisPage() {
  return (
    <ResearcherSessionGate>
      <AppFrame>
        <main className="mx-auto grid max-w-7xl gap-5 px-5 py-6 md:px-8 md:py-10">
          <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-8">
            <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">ANALYSIS</p>
            <h1 className="mt-4 text-4xl font-black tracking-[-0.05em] md:text-6xl">资产与语言观察</h1>
            <p className="mt-4 max-w-3xl text-base leading-7 text-[var(--muted)]">
              一源双流：同一个已批准 source span 同时进入资产策展和非诊断性语言观察，但两条 job 独立成功、失败和重试。
            </p>
          </section>
          <AssetReview />
          <PersonalTrend />
        </main>
      </AppFrame>
    </ResearcherSessionGate>
  );
}
