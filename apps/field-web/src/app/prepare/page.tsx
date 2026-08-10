import { AppFrame } from "@/components/app-frame";
import { ResearcherSessionGate } from "@/features/auth/researcher-session-gate";
import { PreparationWorkspace } from "@/features/prepare/preparation-workspace";

export default function PreparePage() {
  return (
    <ResearcherSessionGate>
      <AppFrame>
        <PreparationWorkspace />
      </AppFrame>
    </ResearcherSessionGate>
  );
}
