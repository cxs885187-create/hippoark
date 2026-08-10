"use client";

import { useEffect, useState } from "react";

import { probeResearcherSession } from "@/features/auth/researcher-session-model";
import { product } from "@/lib/product";

export default function RootPage() {
  const [message, setMessage] = useState("正在验证研究员登录态");

  useEffect(() => {
    let isActive = true;

    void probeResearcherSession().then((authenticated) => {
      if (!isActive) {
        return;
      }

      setMessage(authenticated ? "登录态有效，正在进入今日任务" : "未检测到登录态，正在进入登录页");
      window.location.replace(authenticated ? "/today" : "/login");
    });

    return () => {
      isActive = false;
    };
  }, []);

  return (
    <main className="grid min-h-[100dvh] place-items-center bg-[var(--surface)] px-5 text-center">
      <div>
        <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">{product.registrationVersion}</p>
        <h1 className="mt-4 text-3xl font-black">{product.shortName}</h1>
        <p className="mt-4 text-[var(--muted)]">{message}</p>
      </div>
    </main>
  );
}
