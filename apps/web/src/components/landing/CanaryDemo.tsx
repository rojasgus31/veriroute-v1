"use client";

import { useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { gsap, useGSAP } from "@/lib/gsap";
import { buttonVariants } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import type { ProviderRow } from "./data";

type Mode = "pass" | "leak";

const stepCopy: Record<Mode, string[]> = {
  pass: [
    "Tracer hidden in the test prompt",
    "Prompt sent to the provider",
    "Nothing opened the tracer",
    "Answer matched the real model",
  ],
  leak: [
    "Tracer hidden in the test prompt",
    "Prompt sent to the provider",
    "Someone opened the tracer",
    "Score set to 0 and routing stopped",
  ],
};

export function CanaryDemo({ providers }: { providers: ProviderRow[] }) {
  const root = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const scoreEl = useRef<HTMLSpanElement>(null);

  const [selected, setSelected] = useState(0);
  const [mode, setMode] = useState<Mode>("pass");
  const [active, setActive] = useState(-1);
  const [done, setDone] = useState(false);

  const provider = providers[selected] ?? providers[0];
  const target = mode === "leak" ? 0 : provider.trust_score;

  const { contextSafe } = useGSAP({ scope: root });

  const reset = () => {
    setActive(-1);
    setDone(false);
    if (scoreEl.current) scoreEl.current.textContent = "—";
  };

  const run = contextSafe((nextMode: Mode) => {
    setMode(nextMode);
    reset();

    const finalScore = nextMode === "leak" ? 0 : provider.trust_score;
    const tl = gsap.timeline();
    const counter = { v: 0 };

    stepCopy[nextMode].forEach((_, i) => {
      tl.add(() => setActive(i), 0.15 + i * 0.32);
    });
    tl.add(() => setDone(true), 0.15 + 4 * 0.32);

    tl.to(
      counter,
      {
        v: finalScore,
        duration: 0.9,
        ease: "expo.out",
        onUpdate: () => {
          if (scoreEl.current) scoreEl.current.textContent = String(Math.round(counter.v));
        },
      },
      0.6,
    );
  });

  return (
    <div ref={root} className="grid gap-6">
      <div className="flex flex-col gap-2">
        <div className="grid content-start gap-1.5" role="radiogroup" aria-label="Choose a provider to check">
          {providers.map((p, i) => {
            const isSelected = i === selected;
            return (
              <button
                key={p.provider_id}
                type="button"
                role="radio"
                aria-checked={isSelected}
                onClick={() => {
                  setSelected(i);
                  reset();
                }}
                className={cn(
                  "relative flex items-center justify-between gap-4 rounded-[var(--radius-control)] border border-transparent bg-transparent px-4 py-3.5 text-left outline-none transition-colors duration-200",
                  isSelected ? "text-[var(--ink-text)]" : "text-[var(--ink-text-2)] hover:text-[var(--ink-text)]",
                )}
              >
                {isSelected && (
                  <motion.span
                    layoutId="provider-indicator"
                    className="absolute inset-0 rounded-[var(--radius-control)] border border-[var(--ink-hair-strong)] bg-[var(--ink-raised)]"
                    transition={{ duration: 0.34, ease: [0.16, 1, 0.3, 1] }}
                  />
                )}
                <span className="relative min-w-0">
                  <span className="block truncate text-[15px] font-medium">{p.name}</span>
                </span>
                <span data-numeric className="relative shrink-0 text-[15px]">
                  {p.trust_score}
                  <span className="text-[13px] text-[var(--ink-text-2)]">/100</span>
                </span>
              </button>
            );
          })}
        </div>

        <div className="mt-auto grid gap-2 rounded-[10px] border border-[var(--ink-hair)] p-5">
          <p className="text-[13px] text-[var(--ink-text-2)]">How scoring works</p>
          <p className="text-[15px] leading-7 text-[var(--ink-text-2)]">
            A new provider starts at <span data-numeric className="text-[var(--ink-text)]">85</span> and
            earns the rest. One leak sets it to{" "}
            <span data-numeric className="text-[var(--ink-danger)]">0</span> and it stops getting traffic.
          </p>
        </div>
      </div>

      <div
        ref={panel}
        className="relative overflow-hidden rounded-[10px] border border-[var(--ink-hair-strong)] bg-[var(--ink-card)] p-5 sm:p-6"
      >
        <div className="flex items-start justify-between gap-4">
          <div className="min-w-0">
            <p className="text-[13px] text-[var(--ink-text-2)]">Checking</p>
            <p className="mt-1 truncate text-[15px] text-[var(--ink-text)]">{provider.name}</p>
          </div>
          <div className="text-right">
            <p className="text-[13px] text-[var(--ink-text-2)]">Score</p>
            <p data-numeric className="text-[34px] leading-none text-[var(--ink-text)]">
              <span ref={scoreEl}>—</span>
              <span className="text-[18px] text-[var(--ink-text-2)]">/100</span>
            </p>
          </div>
        </div>

        <ol aria-live="polite" className="m-0 mt-6 grid list-none gap-2.5 p-0">
          {stepCopy[mode].map((text, i) => {
            const isDone = active > i || (active === i && done);
            const isActive = active === i && !done;
            const isBad = mode === "leak" && i >= 2 && isDone;
            return (
              <li key={text} className="flex items-center gap-3 rounded-[var(--radius-control)] px-3 py-2.5 text-[14.5px]">
                <span
                  className={cn(
                    "flex size-5 shrink-0 items-center justify-center rounded-full border text-[11px] transition-colors duration-200",
                    isBad
                      ? "border-[var(--ink-danger)] bg-[var(--ink-danger)] text-white"
                      : isDone
                        ? "border-[var(--ink-accent)] bg-[var(--ink-accent)] text-[var(--ink-accent-ink)]"
                        : isActive
                          ? "border-[var(--ink-accent)] text-[var(--ink-accent)]"
                          : "border-[var(--ink-hair-strong)] text-[var(--ink-text-2)]",
                  )}
                >
                  {isDone ? "✓" : <span aria-hidden="true" className="size-1.5 rounded-full bg-current" />}
                </span>
                <span className={cn(isDone || isActive ? "text-[var(--ink-text)]" : "text-[var(--ink-text-2)]")}>
                  {text}
                </span>
              </li>
            );
          })}
        </ol>

        <div className="mt-6 flex flex-wrap items-center gap-3">
          <button
            type="button"
            data-run-check
            onClick={() => run("pass")}
            className={cn(buttonVariants({ size: "lg" }), "press h-10 rounded-[var(--radius-control)] px-4")}
          >
            Run the check
          </button>
          <button
            type="button"
            onClick={() => run("leak")}
            className={cn(
              buttonVariants({ variant: "outline", size: "lg" }),
              "press h-10 rounded-[var(--radius-control)] border-[var(--ink-hair-strong)] bg-transparent px-4 text-[var(--ink-text)] hover:bg-[var(--ink-raised)]",
            )}
          >
            Show a provider that leaks
          </button>
        </div>

        <AnimatePresence>
          {done && (
            <motion.p
              key={mode}
              initial={{ opacity: 0, y: 6 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 0.3, ease: [0.16, 1, 0.3, 1] }}
              className={cn(
                "mt-5 rounded-[var(--radius-control)] px-3.5 py-2.5 text-[14px]",
                mode === "leak"
                  ? "bg-[color-mix(in_oklch,var(--ink-danger),transparent_88%)] text-[var(--ink-danger)]"
                  : "bg-[color-mix(in_oklch,var(--ink-accent),transparent_90%)] text-[var(--ink-accent)]",
              )}
            >
              {mode === "leak"
                ? "Kept the prompt. Removed from routing."
                : `Passed both checks. Score ${target} of 100.`}
            </motion.p>
          )}
        </AnimatePresence>

        <p className="mt-5 text-[13px] leading-5 text-[var(--ink-text-2)]">
          A walkthrough of the real check, run here in your browser. Live results come from the gateway.
        </p>
      </div>
    </div>
  );
}
