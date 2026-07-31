import type { Metadata } from "next";

import { product } from "@/lib/product";

import "./globals.css";

export const metadata: Metadata = {
  title: product.shortName,
  description: product.nameZh,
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
