"use client";

import { useEffect, useState } from "react";
import type { ReactNode } from "react";

import { probeResearcherSession } from "./researcher-session-model.ts";

export function ResearcherSessionGate({
  children,
  redirectTo = "/login",
}: Readonly<{
  children: ReactNode;
  redirectTo?: string;
}>) {
  const [isAllowed, setIsAllowed] = useState(false);

  useEffect(() => {
    let isActive = true;

    void probeResearcherSession().then((authenticated) => {
      if (!isActive) {
        return;
      }

      if (authenticated) {
        setIsAllowed(true);
        return;
      }

      window.location.replace(redirectTo);
    });

    return () => {
      isActive = false;
    };
  }, [redirectTo]);

  if (!isAllowed) {
    return (
      <main className="grid min-h-[100dvh] place-items-center bg-[var(--surface)] px-5 text-center">
        <div className="rounded-3xl border border-[var(--line)] bg-white px-7 py-8 shadow-sm">
          <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">AUTH CHECK</p>
          <p className="mt-3 text-sm text-[var(--muted)]">正在验证研究员登录态，请稍候。</p>
        </div>
      </main>
    );
  }

  return <>{children}</>;
}
