import Link from "next/link";

import { AppFrame } from "@/components/app-frame";
import { ResearcherSessionGate } from "@/features/auth/researcher-session-gate";

export default function TodayPage() {
  return (
    <ResearcherSessionGate>
      <AppFrame>
        <main className="mx-auto max-w-7xl px-5 py-10 md:px-8 md:py-14">
          <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-7 shadow-sm md:p-10">
            <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">TODAY</p>
            <h1 className="mt-4 max-w-3xl text-4xl font-black tracking-[-0.04em] md:text-6xl">今日采集任务</h1>
            <p className="mt-5 max-w-3xl text-lg leading-8 text-[var(--muted)]">
              只显示匿名编码、经授权称呼和任务状态。真实任务数据会在登录与会话 API 接入后替换这里的合成数据。
            </p>
            <div className="mt-8 grid gap-4 md:grid-cols-4">
              {[
                ["待访谈", "2", "等待准备"],
                ["待复核", "5", "转录与证据"],
                ["撤回补救", "0", "当前为空"],
                ["备份状态", "正常", "本地快照"],
              ].map(([label, value, detail]) => (
                <article className="rounded-2xl border border-[var(--line)] bg-white px-5 py-5" key={label}>
                  <p className="text-sm text-[var(--muted)]">{label}</p>
                  <p className="mt-3 text-3xl font-black">{value}</p>
                  <p className="mt-2 text-xs text-[var(--muted)]">{detail}</p>
                </article>
              ))}
            </div>
            <Link className="mt-8 inline-flex rounded-full bg-[var(--accent)] px-5 py-3 text-sm font-semibold text-white" href="/prepare">
              准备新访谈
            </Link>
          </section>
        </main>
      </AppFrame>
    </ResearcherSessionGate>
  );
}
