"use client";

import { useSearchParams } from "next/navigation";

import { ElderPairingGate } from "./elder-pairing-gate";
import { ElderSession } from "./elder-session";

export function ElderSessionRoute() {
  const searchParams = useSearchParams();
  const sessionId = searchParams.get("session_id") ?? undefined;
  const subjectId = searchParams.get("subject_id") ?? undefined;

  if (!sessionId || !subjectId) {
    return <ElderSession sessionId={sessionId} subjectId={subjectId} />;
  }

  return (
    <ElderPairingGate sessionId={sessionId}>
      <ElderSession sessionId={sessionId} subjectId={subjectId} />
    </ElderPairingGate>
  );
}
