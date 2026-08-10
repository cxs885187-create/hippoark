"use client";

import { useState } from "react";

import { ScopeChecklist } from "./scope-checklist";
import { ConsentConfirmation, ConsentScopeId, buildConsentConfirmation } from "./consent-wizard-model.ts";

export type ConsentApi = {
  confirm(confirmation: ConsentConfirmation): Promise<ConsentConfirmation>;
};

const localConsentApi: ConsentApi = {
  async confirm(confirmation) {
    return confirmation;
  },
};

export function ConsentWizard({
  api = localConsentApi,
  subjectId,
  onConfirmed,
  onScopesChange,
}: {
  api?: ConsentApi;
  subjectId: string;
  onConfirmed?: (confirmation: ConsentConfirmation) => void;
  onScopesChange?: (scopes: ConsentScopeId[]) => void;
}) {
  const [selectedScopes, setSelectedScopes] = useState<ConsentScopeId[]>([]);
  const [previousVersion, setPreviousVersion] = useState(0);
  const [status, setStatus] = useState("尚未确认授权范围");

  function toggleScope(scope: ConsentScopeId) {
    setSelectedScopes((current) => {
      const next = current.includes(scope) ? current.filter((item) => item !== scope) : [...current, scope];
      onScopesChange?.(next);
      return next;
    });
  }

  async function confirm() {
    const confirmation = buildConsentConfirmation({ subjectId, selectedScopes, previousVersion });
    const saved = await api.confirm(confirmation);

    setPreviousVersion((version) => version + 1);
    setStatus(`已生成 ${saved.consentVersion}`);
    onConfirmed?.(saved);
  }

  return (
    <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-6 shadow-sm">
      <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">CONSENT</p>
      <h2 className="mt-3 text-2xl font-black tracking-[-0.03em]">逐用途授权</h2>
      <p className="mt-3 text-sm leading-7 text-[var(--muted)]">
        每一项用途都单独解释、单独勾选。外部模型默认关闭，比赛演示也必须独立授权。
      </p>
      <div className="mt-5">
        <ScopeChecklist onToggle={toggleScope} selectedScopes={selectedScopes} />
      </div>
      <button className="mt-5 rounded-full bg-[var(--accent)] px-5 py-3 text-sm font-semibold text-white" onClick={confirm} type="button">
        确认授权范围
      </button>
      <p className="mt-3 text-sm text-[var(--muted)]" role="status">
        {status}
      </p>
    </section>
  );
}
