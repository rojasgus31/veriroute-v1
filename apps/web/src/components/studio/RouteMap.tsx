import type { Provider } from "./useStudio";

const MAX = 6;
const ROW = 48;
const W = 640;

type Tone = "ready" | "pending" | "removed";
const tone = (p: Provider): Tone => (p.canary_breached ? "removed" : p.ready === false ? "pending" : "ready");

/**
 * Static diagram of how a request is routed: one request enters the gateway and fans out
 * to providers. Ready providers carry a solid accent path, providers missing a key a dashed
 * path, and providers removed after a canary leak a broken path with a cross.
 */
export function RouteMap({ providers }: { providers: Provider[] }) {
  const shown = providers.slice(0, MAX);
  const extra = providers.length - shown.length;
  const H = Math.max(shown.length, 1) * ROW + 24;
  const cy = H / 2;
  const rowY = (i: number) => 12 + ROW / 2 + i * ROW;

  return (
    <figure className="m-0 overflow-hidden rounded-xl border bg-card p-3 sm:p-4">
      <svg
        viewBox={`0 0 ${W} ${H}`}
        role="img"
        aria-label={`Routing map: requests enter the SolRoute gateway and reach ${shown.length} provider${shown.length === 1 ? "" : "s"}.`}
        className="block h-auto w-full"
      >
        {/* request to gateway */}
        <path d={`M112 ${cy} H196`} className="fill-none stroke-input" strokeWidth={1.5} />
        {shown.map((p, i) => {
          const t = tone(p);
          const y = rowY(i);
          const d = `M316 ${cy} C 380 ${cy}, 380 ${y}, 440 ${y}`;
          return (
            <g key={p.provider_id}>
              <path
                d={d}
                className={t === "ready" ? "fill-none stroke-primary" : t === "pending" ? "fill-none stroke-muted-foreground" : "fill-none stroke-destructive"}
                strokeWidth={1.5}
                strokeDasharray={t === "ready" ? undefined : t === "pending" ? "4 4" : "2 5"}
                opacity={t === "ready" ? 1 : 0.7}
              />
              <rect x={440} y={y - 18} width={192} height={36} rx={8} className="fill-background stroke-input" />
              <circle cx={456} cy={y} r={4} className={t === "ready" ? "fill-primary" : t === "pending" ? "fill-muted-foreground" : "fill-destructive"} />
              <text x={470} y={y + 4} className="fill-foreground text-[12px]" style={{ fontFamily: "var(--sans)" }}>
                {p.name.length > 15 ? `${p.name.slice(0, 14)}…` : p.name}
              </text>
              <text x={624} y={y + 4} textAnchor="end" className="fill-muted-foreground text-[11px]" style={{ fontFamily: "var(--mono)", fontVariantNumeric: "tabular-nums" }}>
                {t === "removed" ? "removed" : p.trust_score}
              </text>
            </g>
          );
        })}

        <rect x={8} y={cy - 18} width={104} height={36} rx={8} className="fill-background stroke-input" />
        <text x={60} y={cy + 4} textAnchor="middle" className="fill-foreground text-[12px]" style={{ fontFamily: "var(--sans)" }}>Your request</text>

        <rect x={196} y={cy - 22} width={120} height={44} rx={10} className="fill-secondary stroke-primary" strokeWidth={1.5} />
        <text x={256} y={cy + 4} textAnchor="middle" className="fill-foreground text-[13px]" style={{ fontFamily: "var(--sans)", fontWeight: 500 }}>SolRoute</text>
      </svg>
      <figcaption className="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground">
        <Legend className="bg-primary" label="Ready" />
        <Legend className="bg-muted-foreground" label="Needs key" />
        <Legend className="bg-destructive" label="Removed" />
        {extra > 0 && <span className="ml-auto tabular-nums">+{extra} more below</span>}
      </figcaption>
    </figure>
  );
}

function Legend({ className, label }: { className: string; label: string }) {
  return (
    <span className="inline-flex items-center gap-1.5">
      <span className={`size-2 rounded-full ${className}`} />
      {label}
    </span>
  );
}
