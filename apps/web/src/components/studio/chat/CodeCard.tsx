"use client";

import { useEffect, useState } from "react";
import { CheckIcon, CopyIcon } from "lucide-react";
import { codeToHtml } from "shiki";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { solrouteInk } from "./code-theme";

/** Highlight with the SolRoute theme. Unknown languages fall back to plain text instead of failing. */
async function highlight(code: string, language: string): Promise<string> {
  try {
    return await codeToHtml(code, { lang: language, theme: solrouteInk });
  } catch {
    return codeToHtml(code, { lang: "text", theme: solrouteInk });
  }
}

/** A fenced code block as a card: language label, copy button, highlighted body. */
export function CodeCard({ code, language }: { code: string; language?: string }) {
  const lang = language?.trim() || "text";
  const [html, setHtml] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    let alive = true;
    highlight(code, lang)
      .then((out) => alive && setHtml(out))
      .catch(() => alive && setHtml(null));
    return () => {
      alive = false;
    };
  }, [code, lang]);

  async function copy() {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      /* clipboard blocked: nothing to confirm */
    }
  }

  return (
    <figure className="mx-0 my-3 overflow-hidden rounded-xl border border-border bg-[var(--code-bg)] text-[var(--code-text)]">
      <figcaption className="flex items-center justify-between gap-2 border-b border-border bg-card px-3 py-2">
        <span className="flex min-w-0 items-center gap-2 font-mono text-xs text-muted-foreground">
          <span aria-hidden className="size-1.5 shrink-0 rounded-full bg-[var(--code-keyword)]" />
          <span className="truncate">{lang}</span>
        </span>
        <Tooltip>
          <TooltipTrigger
            render={
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                aria-label={copied ? "Code copied" : "Copy code"}
                className="text-muted-foreground"
                onClick={copy}
              />
            }
          >
            {copied ? <CheckIcon className="text-primary" /> : <CopyIcon />}
          </TooltipTrigger>
          <TooltipContent>{copied ? "Copied" : "Copy"}</TooltipContent>
        </Tooltip>
      </figcaption>
      {html ? (
        <div className="chat-code max-h-96 overflow-auto" dangerouslySetInnerHTML={{ __html: html }} />
      ) : (
        <pre className="m-0 max-h-96 overflow-auto p-4 font-mono text-[13px] leading-6 text-[var(--code-text)]">
          <code>{code}</code>
        </pre>
      )}
    </figure>
  );
}
