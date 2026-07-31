import { StaticShellPage } from "@/components/static-shell-page";

export default function FamilyPreviewPage() {
  return (
    <StaticShellPage
      eyebrow="FAMILY"
      title="家庭共享预览"
      description="只展示经过授权和复核的家庭可见内容，原始录音、原始转录和未授权分析不进入此视图。"
    />
  );
}
