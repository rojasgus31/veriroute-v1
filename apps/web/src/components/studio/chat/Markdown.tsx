"use client";

import { Children, isValidElement, type ReactElement, type ReactNode } from "react";
import Markdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { CodeCard } from "./CodeCard";

/** Text inside a React node, for code that the markdown parser split into pieces. */
function textOf(node: ReactNode): string {
  if (typeof node === "string" || typeof node === "number") return String(node);
  if (Array.isArray(node)) return node.map(textOf).join("");
  if (isValidElement<{ children?: ReactNode }>(node)) return textOf(node.props.children);
  return "";
}

const components: Components = {
  p: ({ children }) => <p className="my-2 first:mt-0 last:mb-0">{children}</p>,
  strong: ({ children }) => <strong className="font-semibold text-foreground">{children}</strong>,
  em: ({ children }) => <em className="italic">{children}</em>,
  a: ({ href, children }) => (
    <a
      href={href}
      target="_blank"
      rel="noopener noreferrer"
      className="break-words font-medium text-primary underline decoration-primary/40 underline-offset-4 transition-colors hover:decoration-primary focus-visible:rounded-sm focus-visible:ring-3 focus-visible:ring-ring/50 focus-visible:outline-none"
    >
      {children}
    </a>
  ),
  // Images stay as links: loading a remote image would contact a third-party host from the page.
  img: ({ src, alt }) => {
    const href = typeof src === "string" ? src : undefined;
    return (
      <a href={href} target="_blank" rel="noopener noreferrer" className="break-all text-primary underline decoration-primary/40 underline-offset-4">
        {alt || href}
      </a>
    );
  },
  h1: ({ children }) => <h3 className="mt-5 mb-2 text-lg font-semibold tracking-tight text-foreground first:mt-0">{children}</h3>,
  h2: ({ children }) => <h3 className="mt-5 mb-2 text-base font-semibold tracking-tight text-foreground first:mt-0">{children}</h3>,
  h3: ({ children }) => <h4 className="mt-4 mb-1.5 text-sm font-semibold text-foreground first:mt-0">{children}</h4>,
  h4: ({ children }) => <h4 className="mt-4 mb-1.5 text-sm font-medium text-foreground first:mt-0">{children}</h4>,
  ul: ({ children }) => <ul className="my-2 grid list-disc gap-1 pl-5 marker:text-muted-foreground">{children}</ul>,
  ol: ({ children }) => <ol className="my-2 grid list-decimal gap-1 pl-5 marker:text-muted-foreground">{children}</ol>,
  li: ({ children }) => <li className="pl-1">{children}</li>,
  blockquote: ({ children }) => (
    <blockquote className="mx-0 my-3 rounded-xl bg-muted/50 px-4 py-2.5 text-muted-foreground ring-1 ring-border [&_p]:my-1">
      {children}
    </blockquote>
  ),
  hr: () => <hr className="my-4 border-border" />,
  table: ({ children }) => (
    <div className="my-3 overflow-x-auto rounded-xl border">
      <table className="w-full border-collapse text-left text-sm">{children}</table>
    </div>
  ),
  thead: ({ children }) => <thead className="bg-muted/50">{children}</thead>,
  th: ({ children }) => <th className="border-b px-3 py-2 font-medium text-foreground">{children}</th>,
  td: ({ children }) => <td className="border-b px-3 py-2 align-top">{children}</td>,
  tr: ({ children }) => <tr className="last:[&>td]:border-b-0">{children}</tr>,
  // Fenced blocks arrive as <pre><code class="language-x">. Render them as a card instead.
  pre: ({ children }) => {
    const child = Children.toArray(children)[0];
    const el = isValidElement<{ className?: string; children?: ReactNode }>(child) ? (child as ReactElement<{ className?: string; children?: ReactNode }>) : null;
    const language = /language-([\w+#.-]+)/.exec(el?.props.className ?? "")?.[1];
    const code = textOf(el?.props.children ?? children).replace(/\n$/, "");
    return <CodeCard code={code} language={language} />;
  },
  code: ({ children }) => (
    <code className="rounded-md bg-muted px-1.5 py-0.5 font-mono text-[0.85em] text-foreground">{children}</code>
  ),
};

/** Renders a model reply as markdown. Raw HTML is dropped, and links are checked by react-markdown. */
export function MessageMarkdown({ children }: { children: string }) {
  return (
    <div className="min-w-0 break-words text-[15px] leading-7 text-foreground">
      <Markdown remarkPlugins={[remarkGfm]} components={components} skipHtml>
        {children}
      </Markdown>
    </div>
  );
}
