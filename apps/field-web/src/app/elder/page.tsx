import { Suspense } from "react";

import { AppFrame } from "@/components/app-frame";
import { ElderSessionRoute } from "@/features/elder/elder-session-route";

export default function ElderPage() {
  return (
    <AppFrame>
      <Suspense fallback={<div className="px-5 py-8 text-xl">正在读取访谈会话...</div>}>
        <ElderSessionRoute />
      </Suspense>
    </AppFrame>
  );
}
