"use client";

import { useRef, useState } from "react";
import type { ReactNode } from "react";
import { ArrowUpRight, Pause, Play } from "lucide-react";
import { gsap, useGSAP } from "@/lib/gsap";
import { cn } from "@/lib/utils";
import type { ProviderRow } from "@/components/landing/data";
import type { Tile } from "./Atlas";

type Tone = "dark" | "light" | "accent";

const tones: Record<Tone, string> = {
  dark: "bg-[var(--ink-card)] text-[var(--ink-text)] border-[var(--ink-hair-strong)]",
  light: "bg-[#eef0f5] text-[#0b0d14] border-[#eef0f5]",
  accent: "bg-[var(--ink-accent)] text-[var(--ink-accent-ink)] border-[var(--ink-accent)]",
};

function Card({ tone = "dark", href, label, children }: { tone?: Tone; href?: string; label?: string; children: ReactNode }) {
  const base = cn("flex h-full w-full flex-col justify-end overflow-hidden rounded-[10px] border p-6", tones[tone]);
  if (!href) return <div className={base}>{children}</div>;
  return (
    <a href={href} aria-label={label} draggable={false} className={cn(base, "atlas-link group relative no-underline")}>
      {children}
      <ArrowUpRight
        aria-hidden="true"
        className="absolute right-4 top-4 size-5 opacity-40 transition-[opacity,transform] duration-200 group-hover:-translate-y-0.5 group-hover:translate-x-0.5 group-hover:opacity-100"
      />
    </a>
  );
}

const Figure = ({ value, text }: { value: string; text: string }) => (
  <>
    <p className="atlas-display m-0 text-[76px] leading-[0.9] tabular-nums">{value}</p>
    <p className="m-0 mt-3 text-[15px]">{text}</p>
  </>
);

const Title = ({ children }: { children: ReactNode }) => <p className="atlas-display m-0 text-[36px] leading-[1.02]">{children}</p>;

function Headline() {
  return (
    <div className="flex h-full w-full flex-col justify-center rounded-[10px] border border-[var(--ink-hair-strong)] bg-[var(--ink-page)] p-7 lg:p-11">
      <h1 className="atlas-display m-0 text-balance text-[44px] font-normal leading-[0.98] text-[var(--ink-text)] lg:text-[64px]">
        Call any AI model. Know the provider is <span className="text-[var(--ink-accent)]">honest</span>
      </h1>
      <p className="m-0 mt-5 max-w-[24rem] text-[17px] leading-[1.55] text-[var(--ink-text-2)]">
        We check every provider before it answers you. Start with $0.50 of test credit
      </p>
      <div className="mt-8 flex flex-wrap items-center gap-3">
        <a href="/studio" draggable={false} className="atlas-button inline-flex h-11 items-center rounded-lg bg-[var(--ink-accent)] px-5 text-[15px] font-medium text-[var(--ink-accent-ink)]">
          Send your first request
        </a>
        <a href="#how-it-works" draggable={false} className="atlas-button inline-flex h-11 items-center rounded-lg border border-[var(--ink-hair-strong)] px-5 text-[15px] font-medium text-[var(--ink-text)]">
          See how it works
        </a>
      </div>
    </div>
  );
}

const lanes = [
  { label: "SunRoute", y: 70, d: "M 120 180 L 330 180 C 385 180, 385 70, 420 70" },
  { label: "Gemini", y: 180, d: "M 120 180 L 420 180" },
  { label: "Groq", y: 290, d: "M 120 180 L 330 180 C 385 180, 385 290, 420 290" },
];

/* One request at a time: each lane gets a 2.4 s turn in a 7.2 s cycle. */
const LANE_MOTION = 2.0;
const LANE_PAUSE = 0.4;
const CYCLE = LANE_MOTION + LANE_PAUSE;

function Router() {
  const svg = useRef<SVGSVGElement>(null);
  const dots = useRef<SVGCircleElement[]>([]);
  const glows = useRef<SVGRectElement[]>([]);
  const paths = useRef<SVGPathElement[]>([]);
  const tl = useRef<gsap.core.Timeline | null>(null);
  const [paused, setPaused] = useState(false);
  /* Built once. Re-renders (the pause button) must not start a second timeline. */
  useGSAP(() => {
    tl.current = gsap.timeline({ repeat: -1 });

    // Animate each dot along its path
    lanes.forEach((lane, i) => {
      const path = paths.current[i];
      const delay = i * CYCLE;

      // Solid almost at once, so it reads clearly on the shared straight stretch
      tl.current!.to(dots.current[i], { opacity: 1, duration: 0.12, ease: "none" }, delay);

      // Motion along path
      tl.current!.to(
        dots.current[i],
        {
          motionPath: { path, align: "center", alignOrigin: [0.5, 0.5] },
          duration: LANE_MOTION,
          ease: "power1.inOut",
        },
        delay,
      );

      // Fade out
      tl.current!.to(dots.current[i], { opacity: 0, duration: 0.2 }, `${delay}+=${LANE_MOTION}`);

      // Reset to start (all paths begin at 120, 180)
      tl.current!.set(
        dots.current[i],
        {
          attr: { cx: 120, cy: 180, opacity: 0 },
        },
        `${delay}+=${LANE_MOTION + LANE_PAUSE}`,
      );

      // Glow provider box
      tl.current!.to(glows.current[i], { opacity: 1, duration: 0.1 }, `${delay}+=${LANE_MOTION * 0.8}`);
      tl.current!.to(glows.current[i], { opacity: 0, duration: 0.1 }, `${delay}+=${LANE_MOTION}`);
    });
  }, { scope: svg });

  const toggle = () => {
    if (tl.current) {
      tl.current.paused(!tl.current.paused());
      setPaused(!paused);
    }
  };

  return (
    <div className="relative flex h-full w-full items-center overflow-hidden rounded-[10px] border border-[var(--ink-hair-strong)] bg-[var(--ink-page)] px-6">
      <svg ref={svg} viewBox="0 20 560 320" className="block h-full w-full" role="img" aria-label="One request at a time goes through the checks to a provider">
        {lanes.map((l, i) => (
          <path key={l.label} ref={(el) => { if (el) paths.current[i] = el; }} d={l.d} fill="none" stroke="var(--ink-hair-strong)" strokeWidth="1.5" />
        ))}

        {lanes.map((l, i) => (
          <circle key={l.label} ref={(el) => { if (el) dots.current[i] = el; }} className="atlas-pulse" r="5" fill="var(--ink-accent)" cx="120" cy="180" opacity="0" />
        ))}

        <rect x="0" y="152" width="124" height="56" rx="12" fill="var(--ink-raised)" stroke="var(--ink-hair-strong)" />
        <text x="62" y="186" textAnchor="middle" fill="var(--ink-text)" fontSize="16" fontFamily="var(--sans)">Your prompt</text>
        <rect x="200" y="146" width="116" height="68" rx="14" fill="var(--ink-card)" stroke="var(--ink-accent)" />
        <text x="258" y="186" textAnchor="middle" fill="var(--ink-text)" fontSize="16" fontFamily="var(--sans)" fontWeight="500">Checks</text>

        {lanes.map((l, i) => (
          <g key={l.label}>
            <rect x="420" y={l.y - 26} width="138" height="52" rx="12" fill="var(--ink-card)" stroke="var(--ink-hair-strong)" />
            <rect ref={(el) => { if (el) glows.current[i] = el; }} x="420" y={l.y - 26} width="138" height="52" rx="12" fill="none" stroke="var(--ink-accent)" strokeWidth="2" opacity="0" />
            <text x="489" y={l.y + 6} textAnchor="middle" fill="var(--ink-text)" fontSize="16" fontFamily="var(--sans)">{l.label}</text>
          </g>
        ))}
      </svg>
      <button
        type="button"
        onClick={toggle}
        aria-label={paused ? "Play diagram" : "Pause diagram"}
        className="absolute bottom-3 right-3 flex size-8 cursor-pointer items-center justify-center rounded-md border border-transparent bg-transparent p-0 text-[var(--ink-muted)] hover:bg-[var(--ink-raised)] hover:text-[var(--ink-text)]"
      >
        {paused ? <Play className="size-3.5" aria-hidden="true" /> : <Pause className="size-3.5" aria-hidden="true" />}
      </button>
    </div>
  );
}

export function buildTiles(providers: ProviderRow[]): Tile[] {
  const top = providers[0];
  // [id, desktop rect, phone rect, node]
  const layout: [string, Tile["d"], Tile["m"], ReactNode][] = [
    ["headline", [-648, -196, 590, 392], [-171, -340, 342, 456], <Headline key="h" />],
    ["router", [-34, -196, 676, 392], [-171, 138, 342, 250], <Router key="r" />],
    ["model", [-500, -430, 300, 208], [-171, 410, 342, 180],
      <Card key="m" tone="light" href="#checks" label="Real model check"><Title>Real model check</Title></Card>],
    ["fee", [40, -430, 240, 208], [-537, -330, 342, 200], <Card key="f"><Figure value="3%" text="fee per request" /></Card>],
    ["connect", [700, -430, 340, 208], [195, -100, 342, 200],
      <Card key="c" href="#connect" label="Connect your code"><Title>Change one line of code</Title></Card>],
    ["leak", [-300, 220, 300, 196], [-171, -548, 342, 184],
      <Card key="l" tone="accent" href="#checks" label="Privacy leak check"><Title>Privacy leak check</Title></Card>],
    ["credit", [330, 220, 260, 196], [195, -330, 342, 200], <Card key="cr"><Figure value="$0.50" text="free test credit" /></Card>],
    ["top", [700, -196, 270, 220], [-537, -100, 342, 200],
      <Card key="t" href="#providers" label={`Top provider scores ${top.trust_score} of 100`}><Figure value={String(top.trust_score)} text="top provider score" /></Card>],
    ["truth", [-1040, -196, 310, 220], [195, 130, 342, 200],
      <Card key="tr" tone="light" href="/studio#providers" label="Open the Truth Board"><Title>Truth Board</Title></Card>],
    ["host", [-940, 220, 300, 196], [-537, 130, 342, 200],
      <Card key="ho" href="/studio#providers" label="List your GPU"><Title>List your GPU</Title></Card>],
  ];
  return layout.map(([id, d, m, node]) => ({ id, d, m, node }));
}
