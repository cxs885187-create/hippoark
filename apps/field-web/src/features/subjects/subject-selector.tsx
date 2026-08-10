"use client";

export type SubjectSummary = {
  id: string;
  anonymousCode: string;
  authorizedDisplayName: string;
  pendingReviewCount: number;
  consentVersion: string;
};

export const demoSubjects: SubjectSummary[] = [
  {
    id: "subject-a",
    anonymousCode: "HA-ELD-001",
    authorizedDisplayName: "经授权称呼：长者甲",
    pendingReviewCount: 2,
    consentVersion: "subject-a-consent-v1",
  },
  {
    id: "subject-b",
    anonymousCode: "HA-ELD-002",
    authorizedDisplayName: "经授权称呼：长者乙",
    pendingReviewCount: 0,
    consentVersion: "未确认",
  },
];

export function formatSubjectLabel(subject: SubjectSummary): string {
  return `${subject.anonymousCode} · ${subject.authorizedDisplayName}`;
}

export function SubjectSelector({
  subjects = demoSubjects,
  selectedSubjectId,
  onSelect,
}: {
  subjects?: SubjectSummary[];
  selectedSubjectId?: string;
  onSelect?: (subject: SubjectSummary) => void;
}) {
  return (
    <section className="rounded-3xl border border-[var(--line)] bg-white p-6 shadow-sm">
      <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">SUBJECT</p>
      <h2 className="mt-3 text-2xl font-black tracking-[-0.03em]">匿名受试者</h2>
      <p className="mt-3 text-sm leading-7 text-[var(--muted)]">默认只显示匿名编码和经授权称呼，不把真实姓名放进采集工作台。</p>
      <div className="mt-5 grid gap-3">
        {subjects.map((subject) => {
          const selected = subject.id === selectedSubjectId;

          return (
            <button
              className={`rounded-2xl border px-4 py-4 text-left transition ${
                selected ? "border-[var(--accent)] bg-[var(--accent-soft)]" : "border-[var(--line)] hover:border-[var(--accent)]"
              }`}
              key={subject.id}
              onClick={() => onSelect?.(subject)}
              type="button"
            >
              <span className="block font-semibold">{formatSubjectLabel(subject)}</span>
              <span className="mt-2 block text-sm text-[var(--muted)]">
                待复核 {subject.pendingReviewCount} 条 · 授权版本 {subject.consentVersion}
              </span>
            </button>
          );
        })}
      </div>
    </section>
  );
}
