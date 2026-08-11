"use client";

import { useSearchParams } from "next/navigation";

import { ElderSession } from "./elder-session";

export function ElderSessionRoute() {
  const searchParams = useSearchParams();
  const sessionId = searchParams.get("session_id") ?? undefined;
  const subjectId = searchParams.get("subject_id") ?? undefined;

  return <ElderSession sessionId={sessionId} subjectId={subjectId} />;
}
