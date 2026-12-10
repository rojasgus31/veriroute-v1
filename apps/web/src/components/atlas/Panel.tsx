"use client";

import { useEffect, useRef } from "react";
import type { ReactNode } from "react";
import { Plus, X } from "lucide-react";
import { cn } from "@/lib/utils";
import { CanaryDemo } from "@/components/landing/CanaryDemo";
import { Integration } from "@/components/landing/Integration";
import { checks, faqs, journey, type ProviderRow } from "@/components/landing/data";

export const panels = [
  { id: "how-it-works", tab: "How", title: "What happens to a request" },
  { id: "checks", tab: "Checks", title: "What we check" },
  { id: "connect", tab: "Connect", title: "Change one line" },
  { id: "providers", tab: "Hosts", title: "Who is answering" },
  { id: "faq", tab: "FAQ", title: "Questions" },
] as const;

const Label = ({ children }: { children: ReactNode }) => (
  <p className="m-0 font-mono text-[12px] uppercase text-[var(--ink-accent)]">{children}</p>
);

const Lead = ({ children }: { children: ReactNode }) => (
  <p className="m-0 text-[16px] leading-[1.6] text-[var(--ink-text-2)]">{children}</p>
);

function content(id: string, providers: ProviderRow[]) {
  switch (id) {
    case "how-it-works":
      return (
        <>
          <Lead>Two checks run before any provider is allowed to answer you.</Lead>
          <ol className="relative m-0 mt-8 grid list-none gap-0 p-0">
            {journey.map((s) => (
              <li key={s.id} className="atlas-journey relative border-t border-[var(--ink-hair-strong)] py-5 pl-7">
                <span aria-hidden="true" className="atlas-journey-dot absolute left-0 top-7 size-2.5 rounded-full bg-[var(--ink-accent)]" />
                <h3 className="atlas-display m-0 text-[28px] font-normal leading-tight text-[var(--ink-text)]">{s.label}</h3>
                <p className="m-0 mt-1.5 text-[15px] leading-6 text-[var(--ink-text-2)]">{s.body}</p>
              </li>
            ))}
          </ol>
        </>
      );
    case "checks":
      return (
        <>
          <Lead>Four things we handle so you do not have to take a provider at its word.</Lead>
          <div className="mt-8">
            {checks.map((c) => (
              <div key={c.title} className="border-t border-[var(--ink-hair-strong)] py-5">
                <Label>{c.label}</Label>
                <h3 className="atlas-display m-0 mt-2 text-[28px] font-normal leading-tight text-[var(--ink-text)]">{c.title}</h3>
                <p className="m-0 mt-2 text-[15px] leading-6 text-[var(--ink-text-2)]">{c.body}</p>
              </div>
            ))}
          </div>
          <h3 className="atlas-display m-0 mb-4 mt-8 text-[32px] font-normal text-[var(--ink-text)]">Try a check yourself</h3>
          <CanaryDemo providers={providers} />
        </>
      );
    case "connect":
      return <Integration />;
    case "providers":
      return (
        <>
          <Lead>
            Any GPU host can join with an OpenAI-compatible endpoint and a Solana wallet. New hosts start at 85 and earn the rest. Private network
            addresses are blocked.
          </Lead>
          <ol className="m-0 mt-8 list-none p-0">
            {providers.map((p) => (
              <li key={p.provider_id} className="flex items-center justify-between gap-4 border-t border-[var(--ink-hair-strong)] py-4">
                <div className="min-w-0">
                  <p className="m-0 truncate text-[16px] font-medium text-[var(--ink-text)]">{p.name}</p>
                  <p className="m-0 mt-1 text-[13px] text-[var(--ink-text-2)]">{p.canary_breached ? "Kept a prompt. Removed from routing." : "No leak found"}</p>
                </div>
                <p className={cn("atlas-display m-0 text-[40px] leading-none tabular-nums", p.canary_breached ? "text-[var(--ink-danger)]" : "text-[var(--ink-accent)]")}>
                  {p.trust_score}
                </p>
              </li>
            ))}
          </ol>
          <a href="/studio#gpu" className="atlas-button mt-6 inline-flex h-11 items-center rounded-lg bg-[var(--ink-accent)] px-5 text-[15px] font-medium text-[var(--ink-accent-ink)]">
            List your GPU
          </a>
        </>
      );
    default:
      return (
        <>
          {faqs.map((f, i) => (
            <details key={f.q} open={i === 0} className="group border-t border-[var(--ink-hair-strong)]">
              <summary className="flex cursor-pointer list-none items-center justify-between gap-4 py-5 text-[17px] font-medium text-[var(--ink-text)]">
                {f.q}
                <Plus aria-hidden="true" className="size-4 shrink-0 text-[var(--ink-accent)] transition-transform duration-200 group-open:rotate-45" />
              </summary>
              <p className="m-0 pb-5 text-[15px] leading-7 text-[var(--ink-text-2)]">{f.a}</p>
            </details>
          ))}
          <p className="m-0 mt-8 border-t border-[var(--ink-hair-strong)] pt-5 text-[13px] leading-6 text-[var(--ink-muted)]">
            © 2026 SolRoute. Activated credit is non-transferable and non-refundable.{" "}
            <a href="/api/actions/topup" className="text-[var(--ink-text)] underline">Top up with a Solana Blink</a>
          </p>
        </>
      );
  }
}

/** The reading column. Every panel stays in the page so it can be searched and linked to. */
export function Panels({ open, providers }: { open: string; providers: ProviderRow[] }) {
  const refs = useRef(new Map<string, HTMLElement>());

  useEffect(() => {
    if (open) refs.current.get(open)?.focus({ preventScroll: true });
  }, [open]);

  return (
    <>
      {panels.map((p) => {
        const isOpen = open === p.id;
        return (
          <aside
            key={p.id}
            id={`panel-${p.id}`}
            ref={(el) => {
              if (el) refs.current.set(p.id, el);
            }}
            tabIndex={-1}
            aria-labelledby={`title-${p.id}`}
            data-open={isOpen}
            inert={!isOpen}
            className="atlas-panel absolute inset-y-0 left-0 z-20 flex w-full flex-col border-r border-[var(--ink-hair-strong)] bg-[var(--ink-page)] outline-none sm:w-[524px]"
          >
            <div className="flex shrink-0 items-center justify-between gap-3 border-b border-[var(--ink-hair-strong)] pl-2 pr-2">
              <nav aria-label="Sections" className="flex">
                {panels.map((t) => (
                  <a
                    key={t.id}
                    href={`#${t.id}`}
                    aria-current={t.id === p.id ? "page" : undefined}
                    className="flex h-12 items-center px-2.5 font-mono text-[12px] uppercase text-[var(--ink-text-2)] aria-[current=page]:text-[var(--ink-accent)] sm:px-3"
                  >
                    {t.tab}
                  </a>
                ))}
              </nav>
              <a href="#top" aria-label="Close and go back to the map" className="flex size-11 shrink-0 items-center justify-center text-[var(--ink-text)]">
                <X className="size-5" aria-hidden="true" />
              </a>
            </div>
            <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-6 pb-16 pt-8 sm:px-10">
              <h2 id={`title-${p.id}`} className="atlas-display m-0 mb-5 text-[46px] font-normal uppercase leading-[0.95] text-[var(--ink-text)]">
                {p.title}
              </h2>
              {content(p.id, providers)}
            </div>
          </aside>
        );
      })}
    </>
  );
}
