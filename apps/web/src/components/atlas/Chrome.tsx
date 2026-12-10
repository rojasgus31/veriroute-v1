"use client";

import { useState } from "react";
import type { ReactNode } from "react";
import { Pause, Play } from "lucide-react";
import { cn } from "@/lib/utils";

const Mark = () => (
  <svg width="54" height="54" viewBox="0 0 54 54" fill="none" aria-hidden="true">
    <circle cx="27" cy="27" r="19" stroke="var(--ink-accent)" strokeWidth="5" />
    <circle className="atlas-orbit" cx="27" cy="8" r="6" fill="#eef0f5" />
  </svg>
);

const Wordmark = () => (
  <a href="#top" aria-label="SolRoute, back to the map" className="atlas-display text-[34px] leading-none text-[var(--ink-text)] lg:text-[52px]">
    <span className="font-sans font-semibold tracking-[-0.04em]">Sol</span>
    <em>Route</em>
  </a>
);

const NavCell = ({ href, panel, children, className }: { href: string; panel: string; children: ReactNode; className?: string }) => (
  <a
    href={href}
    aria-current={panel === href.slice(1) ? "page" : undefined}
    className={cn(
      "atlas-cell flex items-center justify-center font-mono text-[12.5px] uppercase text-[var(--ink-text)] aria-[current=page]:text-[var(--ink-accent)]",
      className,
    )}
  >
    {children}
  </a>
);

/** The ruled header: hairline cells around a centred wordmark. */
export function TopBar({ panel }: { panel: string }) {
  return (
    <header className="shrink-0 border-b border-[var(--ink-hair-strong)]">
      {/* Small screens */}
      <div className="flex h-14 items-center justify-between px-4 lg:hidden">
        <Wordmark />
        <a href={panel ? "#top" : "#how-it-works"} className="flex h-11 items-center px-2 font-mono text-[13px] uppercase text-[var(--ink-text)]">
          {panel ? "Close" : "Menu"}
        </a>
      </div>

      <nav aria-label="Main" className="hidden h-36 grid-cols-[132px_1fr_392px_1fr_132px] lg:grid">
        <div className="grid grid-rows-[48px_1fr] border-r border-[var(--ink-hair-strong)]">
          <div className="grid grid-cols-2 border-b border-[var(--ink-hair-strong)]">
            <NavCell href="#how-it-works" panel={panel} className="border-r border-[var(--ink-hair-strong)]">How</NavCell>
            <NavCell href="#checks" panel={panel}>Checks</NavCell>
          </div>
          <a href="#top" aria-label="SolRoute home" className="atlas-cell flex items-center justify-center">
            <Mark />
          </a>
        </div>

        <div className="grid grid-rows-[48px_48px_1fr] text-center">
          <div className="border-b border-[var(--ink-hair-strong)]" />
          <p className="atlas-display m-0 self-center whitespace-nowrap text-[22px] text-[var(--ink-text)]">Many models, one API</p>
          <a href="#connect" aria-current={panel === "connect" ? "page" : undefined} className="atlas-cell flex items-center justify-center border-t border-[var(--ink-hair-strong)] font-mono text-[12.5px] uppercase text-[var(--ink-text-2)] aria-[current=page]:text-[var(--ink-accent)]">
            Connect your code
          </a>
        </div>

        <div className="flex items-center justify-center border-x border-[var(--ink-hair-strong)]">
          <Wordmark />
        </div>

        <div className="grid grid-rows-[48px_48px_1fr] text-center">
          <div className="border-b border-[var(--ink-hair-strong)]" />
          <p className="atlas-display m-0 self-center whitespace-nowrap text-[22px] text-[var(--ink-text)]">Checked before it answers</p>
          <a href="/studio#truth" className="atlas-cell flex items-center justify-center border-t border-[var(--ink-hair-strong)] font-mono text-[12.5px] uppercase text-[var(--ink-text-2)]">
            Truth Board
          </a>
        </div>

        <div className="grid grid-rows-[48px_1fr] border-l border-[var(--ink-hair-strong)]">
          <div className="grid grid-cols-2 border-b border-[var(--ink-hair-strong)]">
            <NavCell href="#providers" panel={panel} className="border-r border-[var(--ink-hair-strong)]">Hosts</NavCell>
            <NavCell href="#faq" panel={panel}>FAQ</NavCell>
          </div>
          <div className="p-2">
            <a href="/studio" className="atlas-button atlas-display flex h-full w-full items-center justify-center rounded-md bg-[var(--ink-accent)] text-center text-[22px] leading-tight text-[var(--ink-accent-ink)]">
              Open Studio
            </a>
          </div>
        </div>
      </nav>
    </header>
  );
}

const facts = [
  "Solana devnet is live",
  "3% protocol fee on each request",
  "$0.50 of test credit in your browser",
  "New providers start at 85 out of 100",
  "One prompt leak sets a score to 0",
];

export function Ticker() {
  const [paused, setPaused] = useState(false);
  return (
    <div className="atlas-ticker pointer-events-auto flex h-10 w-[min(400px,calc(100vw-32px))] items-center gap-1 rounded-lg border border-[var(--ink-hair-strong)] bg-[var(--ink-page)] pl-1 pr-3" data-paused={paused}>
      <button
        type="button"
        onClick={() => setPaused(!paused)}
        aria-label={paused ? "Play news ticker" : "Pause news ticker"}
        className="flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-md border border-transparent bg-transparent p-0 text-[var(--ink-text-2)]"
      >
        {paused ? <Play className="size-3.5" aria-hidden="true" /> : <Pause className="size-3.5" aria-hidden="true" />}
      </button>
      <div className="min-w-0 flex-1 overflow-hidden">
        <div className="atlas-marquee flex w-max font-mono text-[12px] uppercase text-[var(--ink-text)]">
          {[0, 1].map((copy) => (
            <p key={copy} aria-hidden={copy === 1} className="m-0 whitespace-nowrap pr-8">
              {facts.join("  •  ")}
            </p>
          ))}
        </div>
      </div>
    </div>
  );
}
