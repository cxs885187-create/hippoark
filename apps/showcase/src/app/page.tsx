/* eslint-disable @next/next/no-img-element */

import Link from "next/link";

import { SiteHeader } from "@/components/site-header";
import { demoFlow, fieldImages, outcomes, publicClaims, showcase } from "@/lib/content";

export default function HomePage() {
  return (
    <div className="min-h-[100dvh]">
      <SiteHeader />
      <main className="mx-auto flex max-w-7xl flex-col gap-24 px-5 py-10 md:px-8 md:py-16">
        <section className="grid gap-10 md:grid-cols-[1.08fr_0.92fr] md:items-end">
          <div className="space-y-8">
            <p className="font-data text-xs tracking-[0.24em] text-[var(--accent)]">FIELD STATION SHOWCASE</p>
            <div className="space-y-5">
              <h1 className="balanced max-w-4xl text-5xl font-black leading-[1.05] tracking-[-0.06em] md:text-7xl">
                让长者的真实叙事，成为可保护、可追溯、可传承的记忆资产。
              </h1>
              <p className="max-w-2xl text-lg leading-8 text-[var(--muted)]">{showcase.summary}</p>
            </div>
            <div className="flex flex-wrap gap-3">
              <Link
                href="/about"
                className="rounded-full bg-[var(--ink)] px-5 py-3 text-sm font-semibold text-white transition active:translate-y-px"
              >
                查看项目说明
              </Link>
              <a
                href="#demo"
                className="rounded-full border border-[var(--line)] px-5 py-3 text-sm font-semibold transition hover:border-[var(--accent)] active:translate-y-px"
              >
                合成演示流程
              </a>
            </div>
          </div>

          <div className="grid grid-cols-5 gap-4">
            <img
              src={fieldImages[0].src}
              alt={fieldImages[0].alt}
              className="col-span-3 aspect-[3/4] w-full rounded-2xl object-cover grayscale"
            />
            <img
              src={fieldImages[1].src}
              alt={fieldImages[1].alt}
              className="col-span-2 mt-16 aspect-[4/5] w-full rounded-2xl object-cover grayscale"
            />
          </div>
        </section>

        <section className="grid gap-5 md:grid-cols-4">
          {publicClaims.map((claim) => (
            <article key={claim.title} className="rounded-2xl border border-[var(--line)] bg-white/36 p-6">
              <h2 className="text-xl font-bold">{claim.title}</h2>
              <p className="mt-4 text-sm leading-7 text-[var(--muted)]">{claim.body}</p>
            </article>
          ))}
        </section>

        <section id="demo" className="grid gap-10 border-t border-[var(--line)] pt-14 md:grid-cols-[0.82fr_1.18fr]">
          <div>
            <h2 className="balanced text-4xl font-black tracking-[-0.05em] md:text-6xl">公开站只讲清楚价值，核心采集另站运行。</h2>
            <p className="mt-6 max-w-xl leading-8 text-[var(--muted)]">
              这里不暴露真实 Field API，也不放研究员登录、老人端和家庭端入口。比赛演示使用合成数据，真实采集在本地 Field Web 中完成。
            </p>
          </div>
          <div className="rounded-2xl border border-[var(--line)] bg-white/42 p-6">
            <ol className="grid gap-4">
              {demoFlow.map((item, index) => (
                <li key={item} className="grid grid-cols-[3rem_1fr] gap-4 border-b border-[var(--line)] pb-4 last:border-b-0 last:pb-0">
                  <span className="font-data text-sm text-[var(--accent)]">{String(index + 1).padStart(2, "0")}</span>
                  <span className="leading-7 text-[var(--ink)]">{item}</span>
                </li>
              ))}
            </ol>
          </div>
        </section>

        <section className="grid gap-6 border-t border-[var(--line)] pt-14 md:grid-cols-[1fr_2fr]">
          <h2 className="text-3xl font-black tracking-[-0.04em] md:text-5xl">面向评审可直接说明的交付结果</h2>
          <div className="grid gap-4 md:grid-cols-2">
            {outcomes.map((item) => (
              <p key={item} className="rounded-2xl bg-[var(--accent-soft)] p-5 leading-7 text-[var(--ink)]">
                {item}
              </p>
            ))}
          </div>
        </section>
      </main>
    </div>
  );
}
