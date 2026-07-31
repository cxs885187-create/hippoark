import { SiteHeader } from "@/components/site-header";
import { publicClaims, showcase } from "@/lib/content";

const sections = [
  {
    title: "为什么要拆分",
    body: "公开展示站面向比赛评委，负责讲清楚项目创新、伦理边界和演示逻辑。Field Web 面向采集现场，承载认证、录音、复核、Memory 和数据治理，两者不共享入口。",
  },
  {
    title: "核心创新",
    body: "系统把口述证据、长期记忆和智能体追问拆成可审计链路。智能体不能直接碰数据库，只能通过白名单工具、Policy Gate 和受试者隔离上下文访问数据。",
  },
  {
    title: "采集原则",
    body: "真实老人语言信息只能在知情同意后进入本地 Field Station。比赛、软著材料和截图使用合成数据，避免真实老人信息进入公开仓库或展示材料。",
  },
];

export default function AboutPage() {
  return (
    <div className="min-h-[100dvh]">
      <SiteHeader />
      <main className="mx-auto max-w-6xl px-5 py-12 md:px-8 md:py-16">
        <section className="border-b border-[var(--line)] pb-12">
          <p className="font-data text-xs tracking-[0.24em] text-[var(--accent)]">PROJECT BRIEF</p>
          <h1 className="balanced mt-5 max-w-4xl text-5xl font-black leading-[1.08] tracking-[-0.06em] md:text-7xl">
            {showcase.fullName}
          </h1>
          <p className="mt-7 max-w-3xl text-lg leading-8 text-[var(--muted)]">{showcase.summary}</p>
        </section>

        <section className="grid gap-8 py-12">
          {sections.map((section) => (
            <article key={section.title} className="grid gap-4 border-b border-[var(--line)] pb-8 md:grid-cols-[14rem_1fr]">
              <h2 className="text-2xl font-black tracking-[-0.03em]">{section.title}</h2>
              <p className="max-w-3xl leading-8 text-[var(--muted)]">{section.body}</p>
            </article>
          ))}
        </section>

        <section className="grid gap-5 md:grid-cols-2">
          {publicClaims.map((claim) => (
            <article key={claim.title} className="rounded-2xl border border-[var(--line)] bg-white/36 p-6">
              <h2 className="text-xl font-bold">{claim.title}</h2>
              <p className="mt-4 leading-8 text-[var(--muted)]">{claim.body}</p>
            </article>
          ))}
        </section>
      </main>
    </div>
  );
}
