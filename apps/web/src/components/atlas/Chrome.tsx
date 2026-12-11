"use client";

import { cn } from "@/lib/utils";

const links = [
  { id: "how-it-works", label: "How it works" },
  { id: "checks", label: "Checks" },
  { id: "connect", label: "Connect" },
  { id: "providers", label: "Providers" },
  { id: "faq", label: "FAQ" },
];

const Wordmark = () => (
  <a href="#top" aria-label="SunRoute, back to the map" className="flex items-center gap-2.5 text-[var(--ink-text)]">
    <svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path d="M4.85 12.88A7.2 7.2 0 0 1 12.88 4.85M19.15 11.12A7.2 7.2 0 0 1 11.12 19.15" stroke="var(--ink-text)" strokeWidth="2.1" strokeLinecap="round" />
      <path d="M5.5 18.5 18.5 5.5" stroke="var(--ink-accent)" strokeWidth="2.1" strokeLinecap="round" />
      <path d="M5.8 13.8 13.8 5.8M10.2 18.2 18.2 10.2" stroke="var(--ink-accent)" strokeWidth="1.8" strokeLinecap="round" />
    </svg>
    <span className="atlas-display text-[30px] leading-none">
      <span className="font-sans text-[22px] font-semibold tracking-[-0.03em]">Sun</span>
      <em>Route</em>
    </span>
  </a>
);

export function TopBar({ panel }: { panel: string }) {
  return (
    <header className="shrink-0 border-b border-[var(--ink-hair-strong)]">
      <div className="flex h-14 items-center justify-between px-4 lg:hidden">
        <Wordmark />
        <a href={panel ? "#top" : "#how-it-works"} className="flex h-11 items-center px-2 text-[15px] text-[var(--ink-text)]">
          {panel ? "Close" : "Menu"}
        </a>
      </div>

      <div className="hidden h-[72px] grid-cols-[1fr_auto_1fr] items-stretch lg:grid">
        <div className="flex items-center pl-6">
          <Wordmark />
        </div>

        <nav aria-label="Main" className="flex items-stretch border-x border-[var(--ink-hair-strong)]">
          {links.map((l) => (
            <a
              key={l.id}
              href={panel === l.id ? "#top" : `#${l.id}`}
              aria-current={panel === l.id ? "page" : undefined}
              className={cn(
                "atlas-cell flex items-center border-b-2 border-transparent px-5 pt-0.5 text-[14.5px] text-[var(--ink-text-2)] hover:text-[var(--ink-text)]",
                "aria-[current=page]:border-[var(--ink-accent)] aria-[current=page]:text-[var(--ink-text)]",
              )}
            >
              {l.label}
            </a>
          ))}
        </nav>

        <div className="flex items-center justify-end gap-6 pr-4">
          <a href="/studio#truth" className="text-[14.5px] text-[var(--ink-text-2)] transition-colors hover:text-[var(--ink-text)]">
            Truth Board
          </a>
          <a href="/studio" className="atlas-button flex h-10 items-center rounded-lg bg-[var(--ink-accent)] px-5 text-[14.5px] font-medium text-[var(--ink-accent-ink)]">
            Open Studio
          </a>
        </div>
      </div>
    </header>
  );
}
