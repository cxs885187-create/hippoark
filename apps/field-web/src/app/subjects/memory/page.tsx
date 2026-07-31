import { StaticShellPage } from "@/components/static-shell-page";

export default function SubjectMemoryPage() {
  return (
    <StaticShellPage
      eyebrow="MEMORY"
      title="受试者 Memory 下钻"
      description="按匿名 subject_id 查看 L0-L3 记忆、来源证据、冲突保留和撤回重建状态。"
    />
  );
}
