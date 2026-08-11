import { AppFrame } from "@/components/app-frame";
import { ResearcherSessionGate } from "@/features/auth/researcher-session-gate";
import { LiveConsole } from "@/features/live/live-console";

export default function LivePage() {
  return (
    <ResearcherSessionGate>
      <AppFrame>
        <LiveConsole />
      </AppFrame>
    </ResearcherSessionGate>
  );
}
