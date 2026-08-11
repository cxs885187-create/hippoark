import { AppFrame } from "@/components/app-frame";
import { ResearcherSessionGate } from "@/features/auth/researcher-session-gate";
import { FamilyPreview } from "@/features/family/family-preview";

export default function FamilyPreviewPage() {
  return (
    <ResearcherSessionGate>
      <AppFrame>
        <FamilyPreview />
      </AppFrame>
    </ResearcherSessionGate>
  );
}
