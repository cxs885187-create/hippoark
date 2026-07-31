import Link from "next/link";

import { navLinks, showcase } from "@/lib/content";

export function SiteHeader() {
  return (
    <header className="sticky top-0 z-20 border-b border-[var(--line)] bg-[rgba(247,246,242,0.88)] backdrop-blur-md">
      <div className="mx-auto flex h-16 max-w-7xl items-center justify-between px-5 md:px-8">
        <Link href="/" className="text-base font-semibold tracking-[0.18em]">
          {showcase.name}
        </Link>
        <nav className="flex items-center gap-5 text-sm text-[var(--muted)]">
          {navLinks.map((link) => (
            <Link key={link.href} href={link.href} className="transition hover:text-[var(--accent)]">
              {link.label}
            </Link>
          ))}
        </nav>
      </div>
    </header>
  );
}
