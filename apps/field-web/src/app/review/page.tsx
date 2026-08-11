import { AppFrame } from "@/components/app-frame";
import { ResearcherSessionGate } from "@/features/auth/researcher-session-gate";
import { AudioTranscriptReview } from "@/features/review/audio-transcript-review";

export default function ReviewPage() {
  return (
    <ResearcherSessionGate>
      <AppFrame>
        <AudioTranscriptReview />
      </AppFrame>
    </ResearcherSessionGate>
  );
}
