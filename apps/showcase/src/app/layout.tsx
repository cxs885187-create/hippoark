import type { Metadata } from "next";

import "./globals.css";

export const metadata: Metadata = {
  title: "海马体方舟 Showcase",
  description: "海马体方舟老年人口述记忆采集与智能体管理系统公开展示站",
};

export default function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode;
}>) {
  return (
    <html lang="zh-CN">
      <body>{children}</body>
    </html>
  );
}
