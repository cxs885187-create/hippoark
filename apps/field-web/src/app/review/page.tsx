import { StaticShellPage } from "@/components/static-shell-page";

export default function ReviewPage() {
  return (
    <StaticShellPage
      eyebrow="REVIEW"
      title="转录与证据复核"
      description="复核转录版本、PII 脱敏、证据哈希和人工修订记录，避免低置信内容直接进入 Memory。"
    />
  );
}
