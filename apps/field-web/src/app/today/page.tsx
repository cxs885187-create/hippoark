import { StaticShellPage } from "@/components/static-shell-page";

export default function TodayPage() {
  return (
    <StaticShellPage
      eyebrow="TODAY"
      title="今日采集任务"
      description="集中显示待访谈、待复核、撤回补救和备份状态。真实任务数据将在后续登录与会话任务中接入。"
      primaryAction="准备新访谈"
    />
  );
}
