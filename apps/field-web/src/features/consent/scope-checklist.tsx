"use client";

import { ConsentScopeId, consentScopeCatalog } from "./consent-wizard-model.ts";

export function ScopeChecklist({
  selectedScopes,
  onToggle,
}: {
  selectedScopes: ConsentScopeId[];
  onToggle: (scope: ConsentScopeId) => void;
}) {
  return (
    <fieldset className="grid gap-3">
      <legend className="sr-only">授权范围</legend>
      {consentScopeCatalog.map((scope) => (
        <label
          className="grid cursor-pointer grid-cols-[1.25rem_1fr] gap-3 rounded-2xl border border-[var(--line)] bg-white px-4 py-4"
          key={scope.id}
        >
          <input
            checked={selectedScopes.includes(scope.id)}
            className="mt-1 h-5 w-5 accent-[var(--accent)]"
            onChange={() => onToggle(scope.id)}
            type="checkbox"
          />
          <span>
            <span className="flex flex-wrap items-center gap-2 font-semibold">
              {scope.label}
              {scope.requiredForCollection ? (
                <span className="rounded-full bg-[var(--accent-soft)] px-2 py-1 text-xs text-[var(--accent)]">必需</span>
              ) : null}
            </span>
            <span className="mt-2 block text-sm leading-6 text-[var(--muted)]">{scope.description}</span>
          </span>
        </label>
      ))}
    </fieldset>
  );
}
