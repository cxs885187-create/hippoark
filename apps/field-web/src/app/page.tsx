"use client";

import { useEffect } from "react";

import { product } from "@/lib/product";

export default function RootPage() {
  useEffect(() => {
    const target = window.localStorage.getItem("hippoark.researcher.authenticated") === "true" ? "/today" : "/login";
    window.location.replace(target);
  }, []);

  return (
    <main className="grid min-h-[100dvh] place-items-center bg-[var(--surface)] px-5 text-center">
      <div>
        <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">{product.registrationVersion}</p>
        <h1 className="mt-4 text-3xl font-black">{product.shortName}</h1>
        <p className="mt-4 text-[var(--muted)]">正在进入本地采集工作站</p>
      </div>
    </main>
  );
}
