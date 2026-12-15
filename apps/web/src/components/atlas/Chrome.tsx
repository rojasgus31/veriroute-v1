"use client";

import { cn } from "@/lib/utils";
import { SunRouteLogo } from "@/components/SunRouteLogo";

const links = [
  { id: "how-it-works", label: "How it works" },
  { id: "checks", label: "Checks" },
  { id: "connect", label: "Connect" },
  { id: "providers", label: "Providers" },
  { id: "faq", label: "FAQ" },
];

/** Every navigation element is its own card, the same surface as the map tiles. */
const card = cn(
  "atlas-link flex h-11 shrink-0 items-center rounded-[10px] border border-[var(--ink-hair-strong)] bg-[var(--ink-card)] px-4",
  "text-[14.5px] text-[var(--ink-text-2)] no-underline hover:text-[var(--ink-text)]",
  "aria-[current=page]:border-[var(--ink-accent)] aria-[current=page]:text-[var(--ink-text)]",
);

const Wordmark = () => (
  <a href="#top" aria-label="SunRoute, back to the map" className="flex items-center gap-2.5 text-[var(--ink-text)] no-underline">
    <SunRouteLogo size={26} />
    <span className="atlas-display text-[30px] leading-none">
      <span className="font-sans text-[22px] font-semibold tracking-[-0.03em]">Sun</span>
      <em>Route</em>
    </span>
  </a>
);

/**
 * Floating navigation over the map. There is no bar: the logo and each link float as cards
 * in the corners, so the map runs behind them. Hidden while a reading panel is open, since the
 * panel has its own section tabs and close button in the same corner.
 */
export function TopBar({ panel }: { panel: string }) {
  if (panel) return null;
  return (
    <div className="pointer-events-none absolute inset-x-0 top-0 z-30 flex items-start justify-between gap-3 p-4 lg:p-5">
      <div className="pointer-events-auto flex h-14 items-center rounded-[10px] border border-[var(--ink-hair-strong)] bg-[var(--ink-page)] px-4">
        <Wordmark />
      </div>

      <nav aria-label="Main" className="pointer-events-auto flex flex-wrap items-center justify-end gap-2">
        <a href="#how-it-works" className={cn(card, "xl:hidden")}>Menu</a>
        {links.map((l) => (
          <a key={l.id} href={`#${l.id}`} className={cn(card, "hidden xl:flex")}>
            {l.label}
          </a>
        ))}
        <a href="/studio#providers" className={cn(card, "hidden xl:flex")}>Truth Board</a>
        <a
          href="/studio"
          className="atlas-button hidden h-11 shrink-0 items-center rounded-[10px] bg-[var(--ink-accent)] lg:flex px-5 text-[14.5px] font-medium text-[var(--ink-accent-ink)] no-underline"
        >
          Open Studio
        </a>
      </nav>
    </div>
  );
}
