import { StaticShellPage } from "@/components/static-shell-page";

export default function LivePage() {
  return (
    <StaticShellPage
      eyebrow="LIVE"
      title="研究员实时控制台"
      description="实时查看录音、转录、Memory 召回、候选话术、Safety Gate 和人工接管状态。"
      primaryAction="接管对话"
    />
  );
}
