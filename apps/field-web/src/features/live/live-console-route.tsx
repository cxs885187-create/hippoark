"use client";

import { useSearchParams } from "next/navigation";

import { LiveConsole } from "./live-console";

export function LiveConsoleRoute() {
  const searchParams = useSearchParams();
  const sessionId = searchParams.get("session_id") ?? undefined;

  return <LiveConsole sessionId={sessionId} />;
}
