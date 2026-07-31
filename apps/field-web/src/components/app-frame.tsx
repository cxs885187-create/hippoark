import Link from "next/link";

import { product } from "@/lib/product";

const nav = [
  { href: "/today", label: "今日" },
  { href: "/prepare", label: "准备" },
  { href: "/live", label: "实时" },
  { href: "/review", label: "复核" },
  { href: "/data", label: "数据" },
  { href: "/settings", label: "设置" },
];

export function AppFrame({ children }: Readonly<{ children: React.ReactNode }>) {
  return (
    <div className="min-h-[100dvh] bg-[var(--surface)]">
      <header className="border-b border-[var(--line)] bg-white/82">
        <div className="mx-auto flex h-16 max-w-7xl items-center justify-between px-5 md:px-8">
          <Link href="/today" className="font-semibold tracking-[0.08em]">
            {product.shortName}
          </Link>
          <nav className="hidden items-center gap-4 text-sm text-[var(--muted)] md:flex">
            {nav.map((item) => (
              <Link key={item.href} href={item.href} className="transition hover:text-[var(--accent)]">
                {item.label}
              </Link>
            ))}
          </nav>
        </div>
      </header>
      {children}
      <footer className="mx-auto flex max-w-7xl justify-between border-t border-[var(--line)] px-5 py-6 text-xs text-[var(--muted)] md:px-8">
        <span>{product.registrationVersion}</span>
        <span>{product.version}</span>
      </footer>
    </div>
  );
}
