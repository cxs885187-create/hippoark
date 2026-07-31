import { StaticShellPage } from "@/components/static-shell-page";

export default function SettingsPage() {
  return (
    <StaticShellPage
      eyebrow="SETTINGS"
      title="本地工作站设置"
      description="配置本地绑定地址、数据目录、ASR、模型 Provider、降级策略和软著版本信息。"
    />
  );
}
