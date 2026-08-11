import { Suspense } from "react";

import { AppFrame } from "@/components/app-frame";
import { ResearcherSessionGate } from "@/features/auth/researcher-session-gate";
import { LiveConsoleRoute } from "@/features/live/live-console-route";

export default function LivePage() {
  return (
    <ResearcherSessionGate>
      <AppFrame>
        <Suspense fallback={<div className="px-5 py-8 text-xl">正在读取实时会话...</div>}>
          <LiveConsoleRoute />
        </Suspense>
      </AppFrame>
    </ResearcherSessionGate>
  );
}
