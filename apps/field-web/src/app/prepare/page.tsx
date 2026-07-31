import { StaticShellPage } from "@/components/static-shell-page";

export default function PreparePage() {
  return (
    <StaticShellPage
      eyebrow="PREPARE"
      title="访谈准备与授权"
      description="选择匿名受试者、研究条件、授权范围和设备预检。必需 Gate 未通过时不得开始真实采集。"
      primaryAction="开始预检"
    />
  );
}
