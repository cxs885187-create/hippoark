import { AppFrame } from "@/components/app-frame";
import { ResearcherSessionGate } from "@/features/auth/researcher-session-gate";
import { MemoryBrowser } from "@/features/memory/memory-browser";

export default function SubjectMemoryPage() {
  return (
    <ResearcherSessionGate>
      <AppFrame>
        <MemoryBrowser />
      </AppFrame>
    </ResearcherSessionGate>
  );
}
