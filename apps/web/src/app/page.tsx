"use client";

import { useEffect, useMemo, useState } from "react";
import { MotionConfig } from "motion/react";
import { Atlas } from "@/components/atlas/Atlas";
import { Ticker, TopBar } from "@/components/atlas/Chrome";
import { Panels, panels } from "@/components/atlas/Panel";
import { buildTiles } from "@/components/atlas/tiles";
import { fallbackProviders, type ProviderRow } from "@/components/landing/data";

export default function HomePage() {
  const [providers, setProviders] = useState<ProviderRow[]>(fallbackProviders);
  const [panel, setPanel] = useState("");
  const tiles = useMemo(() => buildTiles(providers), [providers]);

  useEffect(() => {
    fetch("/v1/providers/leaderboard")
      .then((r) => r.json())
      .then((d) => {
        if (Array.isArray(d.providers) && d.providers.length > 0) setProviders(d.providers.slice(0, 4));
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    const read = () => {
      const id = window.location.hash.slice(1);
      setPanel(panels.some((p) => p.id === id) ? id : "");
    };
    const escape = (e: KeyboardEvent) => {
      if (e.key === "Escape" && window.location.hash) window.location.hash = "";
    };
    read();
    window.addEventListener("hashchange", read);
    window.addEventListener("keydown", escape);
    return () => {
      window.removeEventListener("hashchange", read);
      window.removeEventListener("keydown", escape);
    };
  }, []);

  return (
    <MotionConfig reducedMotion="user">
      <div className="landing fixed inset-0 flex flex-col overflow-hidden">
        <TopBar panel={panel} />
        <main className="relative min-h-0 flex-1">
          {/* Targets for the in-page links; they take no space and never scroll the map. */}
          {["top", ...panels.map((p) => p.id)].map((id) => (
            <span key={id} id={id} className="pointer-events-none absolute left-0 top-0" />
          ))}
          <section className="hero relative h-full" data-enter="" aria-label="SolRoute map">
            <div className="atlas-world h-full" data-dim={Boolean(panel)}>
              <Atlas tiles={tiles} inert={Boolean(panel)} />
            </div>
            {!panel && (
              <div className="pointer-events-none absolute inset-x-0 bottom-4 z-10 flex flex-col items-center gap-2">
                <Ticker />
                <a href="/studio" className="atlas-button pointer-events-auto flex h-12 w-[calc(100%-32px)] items-center justify-center rounded-lg bg-[var(--ink-accent)] text-[15px] font-medium text-[var(--ink-accent-ink)] lg:hidden">
                  Open Studio
                </a>
              </div>
            )}
          </section>
          <Panels open={panel} providers={providers} />
        </main>
      </div>
    </MotionConfig>
  );
}
