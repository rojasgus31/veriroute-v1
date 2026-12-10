"use client";

import { createContext, useContext, useRef, useState } from "react";
import type { ReactNode } from "react";
import { ArrowUpRight, Check, Pause, Play, ShieldCheck } from "lucide-react";
import { cn } from "@/lib/utils";
import type { ProviderRow } from "@/components/landing/data";
import type { Tile } from "./Atlas";

type Tone = "dark" | "light" | "accent";
const IsCopy = createContext(false);

const tones: Record<Tone, string> = {
  dark: "bg-[var(--ink-card)] text-[var(--ink-text)] border-[var(--ink-hair-strong)]",
  light: "bg-[#eef0f5] text-[#0b0d14] border-[#eef0f5]",
  accent: "bg-[var(--ink-accent)] text-[var(--ink-accent-ink)] border-[var(--ink-accent)]",
};

function Card({ tone = "dark", href, label, children, className }: { tone?: Tone; href?: string; label?: string; children: ReactNode; className?: string }) {
  const copy = useContext(IsCopy);
  const base = cn("flex h-full w-full flex-col overflow-hidden rounded-[10px] border p-5", tones[tone], className);
  if (!href) return <div className={base}>{children}</div>;
  return (
    <a href={href} aria-label={label} tabIndex={copy ? -1 : undefined} draggable={false} className={cn(base, "atlas-link group relative no-underline")}>
      {children}
      <ArrowUpRight
        aria-hidden="true"
        className="absolute right-3 top-3 size-4 opacity-40 transition-[opacity,transform] duration-200 group-hover:-translate-y-0.5 group-hover:translate-x-0.5 group-hover:opacity-100"
      />
    </a>
  );
}

const Figure = ({ value, text }: { value: string; text: string }) => (
  <>
    <p className="atlas-display m-0 mt-auto text-[76px] leading-[0.9]">{value}</p>
    <p className="m-0 mt-2 text-[14px] leading-5">{text}</p>
  </>
);

const Titled = ({ title, text }: { title: string; text: string }) => (
  <>
    <p className="atlas-display m-0 pr-6 text-[27px] leading-[1.05]">{title}</p>
    <p className="m-0 mt-auto text-[14px] leading-5 opacity-80">{text}</p>
  </>
);

function Headline() {
  return (
    <div className="flex h-full w-full flex-col justify-center rounded-[10px] border border-[var(--ink-hair-strong)] bg-[var(--ink-page)] p-7 lg:p-10">
      <h1 className="atlas-display m-0 text-balance text-[46px] font-normal leading-[0.98] text-[var(--ink-text)] lg:text-[62px]">
        Call any AI model. Know the provider is <em className="text-[var(--ink-accent)]">honest.</em>
      </h1>
      <p className="m-0 mt-5 max-w-[26rem] text-[16px] leading-[1.55] text-[var(--ink-text-2)] lg:text-[17px]">
        One API for many AI models. We check that a provider will not keep your prompt and is running the model it advertises.
      </p>
      <div className="mt-6 flex flex-wrap items-center gap-3">
        <a href="/studio" draggable={false} className="atlas-button inline-flex h-11 items-center rounded-lg bg-[var(--ink-accent)] px-5 text-[15px] font-medium text-[var(--ink-accent-ink)]">
          Send your first request
        </a>
        <a href="#how-it-works" draggable={false} className="atlas-button inline-flex h-11 items-center rounded-lg border border-[var(--ink-hair-strong)] px-5 text-[15px] font-medium text-[var(--ink-text)]">
          See how it works
        </a>
      </div>
      <p className="m-0 mt-5 font-mono text-[12.5px] text-[var(--ink-text-2)]">Solana devnet · 3% fee · $0.50 test credit</p>
    </div>
  );
}

const lanes = [
  { label: "SolRoute Devnet", score: 100, y: 70, d: "M 330 180 C 385 180, 385 70, 440 70" },
  { label: "Google Gemini", score: 98, y: 180, d: "M 330 180 L 440 180" },
  { label: "Groq LPU", score: 97, y: 290, d: "M 330 180 C 385 180, 385 290, 440 290" },
];

function Router() {
  const svg = useRef<SVGSVGElement>(null);
  const [paused, setPaused] = useState(false);
  const toggle = () => {
    if (paused) svg.current?.unpauseAnimations();
    else svg.current?.pauseAnimations();
    setPaused(!paused);
  };
  return (
    <div className="flex h-full w-full flex-col overflow-hidden rounded-[10px] border border-[var(--ink-hair-strong)] bg-[var(--ink-page)]">
      <div className="flex h-11 shrink-0 items-center justify-between gap-3 border-b border-[var(--ink-hair)] pl-4 pr-2">
        <p className="m-0 truncate font-mono text-[12.5px] text-[var(--ink-text)]">POST /v1/chat/completions</p>
        <button
          type="button"
          onClick={toggle}
          aria-label={paused ? "Play diagram" : "Pause diagram"}
          className="flex size-8 cursor-pointer items-center justify-center rounded-md border border-transparent bg-transparent p-0 text-[var(--ink-text-2)] hover:bg-[var(--ink-raised)]"
        >
          {paused ? <Play className="size-3.5" aria-hidden="true" /> : <Pause className="size-3.5" aria-hidden="true" />}
        </button>
      </div>

      <div className="flex min-h-0 flex-1 items-center px-4 py-2">
        <svg ref={svg} viewBox="0 20 560 320" className="block h-full w-full" role="img" aria-label="Your request enters the router and goes to a provider that passed both checks">
          <path d="M 120 180 L 200 180" fill="none" stroke="var(--ink-hair-strong)" strokeWidth="1.5" />
          {lanes.map((l) => (
            <path key={l.label} d={l.d} fill="none" stroke="var(--ink-hair-strong)" strokeWidth="1.5" />
          ))}
          <circle className="atlas-pulse" r="4" fill="var(--ink-accent)">
            <animateMotion dur="2.6s" repeatCount="indefinite" path="M 120 180 L 200 180" />
          </circle>
          {lanes.map((l, i) => (
            <circle key={l.label} className="atlas-pulse" r="4" fill="var(--ink-accent)">
              <animateMotion dur="2.6s" begin={`${i * 0.35 - 2.1}s`} repeatCount="indefinite" path={l.d} />
            </circle>
          ))}
          <rect x="0" y="146" width="120" height="68" rx="12" fill="var(--ink-raised)" stroke="var(--ink-hair-strong)" />
          <text x="16" y="175" fill="var(--ink-text)" fontSize="16" fontFamily="var(--sans)" fontWeight="500">request</text>
          <text x="16" y="197" fill="var(--ink-text-2)" fontSize="13" fontFamily="var(--mono)">your prompt</text>
          <rect x="200" y="130" width="130" height="100" rx="14" fill="var(--ink-card)" stroke="var(--ink-accent)" />
          <text x="216" y="166" fill="var(--ink-text)" fontSize="16" fontFamily="var(--sans)" fontWeight="500">router</text>
          <text x="216" y="189" fill="var(--ink-text-2)" fontSize="13" fontFamily="var(--mono)">checks first</text>
          <text x="216" y="210" fill="var(--ink-accent)" fontSize="13" fontFamily="var(--mono)">leak check on</text>
          {lanes.map((l) => (
            <g key={l.label}>
              <rect x="440" y={l.y - 28} width="119" height="56" rx="10" fill="var(--ink-card)" stroke="var(--ink-hair-strong)" />
              <text x="450" y={l.y - 4} fill="var(--ink-text)" fontSize="12.5" fontFamily="var(--sans)" fontWeight="500">{l.label}</text>
              <text x="450" y={l.y + 17} fill="var(--ink-accent)" fontSize="13" fontFamily="var(--mono)">{l.score}/100</text>
            </g>
          ))}
        </svg>
      </div>

      <p className="m-0 flex shrink-0 items-center gap-3 border-t border-[var(--ink-hair)] px-4 py-3 font-mono text-[12.5px] text-[var(--ink-text)]">
        <span className="flex size-5 items-center justify-center rounded-full bg-[var(--ink-accent)] text-[var(--ink-accent-ink)]">
          <Check className="size-3" strokeWidth={3} aria-hidden="true" />
        </span>
        Signed receipt · charged $0.0004
      </p>
    </div>
  );
}

function LeakCheck() {
  const [paused, setPaused] = useState(false);
  return (
    <div data-paused={paused} className="atlas-loop flex h-full w-full flex-col rounded-[10px] border border-[var(--ink-hair-strong)] bg-[var(--ink-raised)] p-5">
      <div className="flex items-center justify-between gap-3">
        <p className="atlas-display m-0 text-[24px] leading-none text-[var(--ink-text)]">Privacy leak check</p>
        <button
          type="button"
          onClick={() => setPaused(!paused)}
          aria-label={paused ? "Play leak check" : "Pause leak check"}
          className="flex size-8 cursor-pointer items-center justify-center rounded-md border border-[var(--ink-hair-strong)] bg-transparent p-0 text-[var(--ink-text-2)]"
        >
          {paused ? <Play className="size-3.5" aria-hidden="true" /> : <Pause className="size-3.5" aria-hidden="true" />}
        </button>
      </div>
      <ol className="m-0 mt-auto grid list-none gap-2.5 p-0 text-[14px] text-[var(--ink-text)]">
        {["Tracer hidden in your prompt", "Answer matched the real model", "Nobody opened the tracer"].map((s, i) => (
          <li key={s} className="atlas-step flex items-center gap-2.5" style={{ animationDelay: `${i * 0.6}s` }}>
            <ShieldCheck className="size-4 text-[var(--ink-accent)]" aria-hidden="true" />
            {s}
          </li>
        ))}
      </ol>
    </div>
  );
}

const PERIOD = 2600;
const GAP = 26;
const TALL = 1430;

export function buildTiles(providers: ProviderRow[]): Tile[] {
  const provider = (p: ProviderRow) => (
    <Card href="#providers" label={`${p.name}, score ${p.trust_score} of 100`}>
      <p className="m-0 pr-6 text-[14px] font-medium leading-5">{p.name}</p>
      <p className={cn("atlas-display m-0 mt-auto text-[68px] leading-[0.9]", p.canary_breached ? "text-[var(--ink-danger)]" : "text-[var(--ink-accent)]")}>
        {p.trust_score}
      </p>
      <p className="m-0 mt-2 text-[13px] text-[var(--ink-text-2)]">{p.canary_breached ? "Kept a prompt. Removed." : "No leak found"}</p>
    </Card>
  );

  const cards: Record<string, ReactNode> = {
    headline: <Headline />,
    router: <Router />,
    leak: <LeakCheck />,
    sdk: (
      <Card href="#connect" label="Connect your code">
        <p className="atlas-display m-0 text-[27px] leading-none">Change one line</p>
        <pre className="m-0 mt-auto font-mono text-[13px] leading-6 text-[var(--ink-text-2)]">{`const client = new OpenAI({\n  baseURL: ".../v1",\n});`}</pre>
      </Card>
    ),
    fee: <Card tone="accent"><Figure value="3%" text="protocol fee on each request" /></Card>,
    model: (
      <Card tone="light" href="#checks" label="Model authenticity check">
        <Titled title="Catches a cheaper model in disguise" text="We ask a question whose exact answer we already know." />
      </Card>
    ),
    credit: <Card><Figure value="$0.50" text="of test credit in your browser" /></Card>,
    zero: <Card tone="light" href="#checks" label="Score after a prompt leak is zero"><Figure value="0" text="score after one prompt leak" /></Card>,
    billing: (
      <Card href="#faq" label="Billing questions">
        <Titled title="No subscription" text="You pay per request. What you do not use comes back." />
      </Card>
    ),
    newnode: <Card tone="accent" href="#providers" label="New providers start at 85"><Figure value="85" text="where a new provider starts" /></Card>,
    editor: (
      <Card tone="light" href="#connect" label="Use it inside Cursor and Claude">
        <Titled title="Inside Cursor and Claude" text="Run the local server and call the same checked providers." />
      </Card>
    ),
    host: (
      <Card href="/studio#gpu" label="List your GPU">
        <Titled title="List your GPU" text="An OpenAI-compatible endpoint and a Solana wallet." />
      </Card>
    ),
    truth: (
      <Card tone="accent" href="/studio#truth" label="Open the Truth Board">
        <Titled title="Truth Board" text="Every provider score, in the open." />
      </Card>
    ),
  };
  const ids = providers.slice(0, 4).map((p, i) => {
    cards[`p${i}`] = provider(p);
    return `p${i}`;
  });
  const p = (i: number) => ids[i % ids.length];

  const desktop = new Map<string, Tile["d"]>();
  const mobile = new Map<string, Tile["m"]>();
  const order: [string, string][] = []; // [tile id, card]
  const seen = new Set<string>();
  const add = (card: string) => {
    const id = seen.has(card) ? `${card}-copy-${order.length}` : card;
    seen.add(card);
    order.push([id, card]);
    return id;
  };

  // Desktop: four rows, each exactly one world wide, so there are no holes when you pan.
  const row = (y: number, h: number, from: number, items: [string, number, string?][]) => {
    const fixed = items.filter(([, w]) => w > 500);
    const free = PERIOD - items.length * GAP - fixed.reduce((n, [, w]) => n + w, 0);
    const flex = items.reduce((n, [, w]) => n + (w > 500 ? 0 : w), 0);
    let x = from;
    for (const [card, base, under] of items) {
      const w = base > 500 ? base : (base * free) / flex;
      const half = (h - GAP) / 2;
      const id = add(card);
      desktop.set(id, [x, y, w, under ? half : h]);
      if (under) desktop.set(add(under), [x, y + half + GAP, w, half]);
      x += w + GAP;
    }
  };
  row(-430, 214, -640, [["sdk", 356], ["fee", 220], ["model", 326], ["credit", 300], ["editor", 326], [p(0), 250], ["host", 326]]);
  row(-190, 400, -648, [["headline", 590], ["router", 676], [p(1), 300, "newnode"], ["truth", 300, p(2)], [p(3), 300, "fee"]]);
  row(236, 220, -648, [["billing", 340], ["zero", 226], ["leak", 400], [p(0), 252], ["host", 300], ["credit", 240], ["model", 326]]);
  row(482, 214, -820, [["editor", 326], ["truth", 300], ["sdk", 356], [p(2), 250], ["billing", 326], ["zero", 240], [p(1), 250]]);

  // Phones: three columns, each exactly one world tall.
  const column = (x: number, y: number, items: [string, number][]) => {
    const fixed = items.filter(([, h]) => h > 250);
    const free = TALL - items.length * 24 - fixed.reduce((n, [, h]) => n + h, 0);
    const flex = items.reduce((n, [, h]) => n + (h > 250 ? 0 : h), 0);
    let at = y;
    for (const [card, base] of items) {
      const h = base > 250 ? base : (base * free) / flex;
      const id = order.find(([id, c]) => c === card && !mobile.has(id))?.[0] ?? add(card);
      mobile.set(id, [x, at, 342, h]);
      at += h + 24;
    }
  };
  column(-171, -330, [["headline", 480], ["router", 270], ["leak", 220], [p(0), 190], ["model", 190]]);
  column(195, -300, [["sdk", 200], ["zero", 200], ["billing", 200], [p(1), 200], ["newnode", 200], ["editor", 200], ["truth", 200]]);
  column(-537, -420, [["fee", 200], ["credit", 200], ["host", 200], [p(2), 200], [p(3), 200], ["model", 200], ["sdk", 200]]);

  return order.map(([id, card]) => ({
    id,
    d: desktop.get(id),
    m: mobile.get(id),
    node: <IsCopy.Provider value={id !== card}>{cards[card]}</IsCopy.Provider>,
    copy: id !== card,
  }));
}
