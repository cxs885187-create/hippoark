import { StaticShellPage } from "@/components/static-shell-page";

export default function ElderPage() {
  return (
    <StaticShellPage
      eyebrow="ELDER"
      title="老人端采集界面"
      description="适老化访谈页只保留当前话题、录音状态、暂停、继续、停止和换题等核心操作。"
      primaryAction="等待配对"
    />
  );
}
