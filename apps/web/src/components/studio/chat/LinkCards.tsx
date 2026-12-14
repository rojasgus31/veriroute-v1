import { ExternalLinkIcon, LinkIcon } from "lucide-react";

const URL_PATTERN = /https?:\/\/[^\s<>()[\]"'`]+[^\s<>()[\]"'`.,;:!?]/g;

/** Up to six distinct http(s) links in a reply, in the order they appear. */
export function extractLinks(text: string): URL[] {
  const seen = new Set<string>();
  const out: URL[] = [];
  for (const raw of text.match(URL_PATTERN) ?? []) {
    try {
      const url = new URL(raw);
      if (seen.has(url.href)) continue;
      seen.add(url.href);
      out.push(url);
    } catch {
      /* not a usable link */
    }
    if (out.length === 6) break;
  }
  return out;
}

/** The links a reply mentions, as cards. The card shows the host and path, read from the URL itself. */
export function LinkCards({ links }: { links: URL[] }) {
  if (links.length === 0) return null;
  return (
    <div className="mt-3 grid gap-2 sm:grid-cols-2" aria-label="Links in this reply">
      {links.map((url) => (
        <a
          key={url.href}
          href={url.href}
          target="_blank"
          rel="noopener noreferrer"
          className="group flex min-w-0 items-center gap-3 rounded-xl border bg-card px-3 py-2.5 text-card-foreground no-underline outline-none transition-[transform,border-color] duration-200 hover:-translate-y-0.5 hover:border-primary/50 focus-visible:ring-3 focus-visible:ring-ring/50 motion-reduce:transition-none motion-reduce:hover:translate-y-0"
        >
          <span className="grid size-8 shrink-0 place-items-center rounded-lg bg-muted text-muted-foreground">
            <LinkIcon className="size-4" />
          </span>
          <span className="grid min-w-0 flex-1 gap-0.5">
            <span className="truncate text-sm font-medium">{url.hostname}</span>
            <span className="truncate font-mono text-xs text-muted-foreground">{url.pathname + url.search}</span>
          </span>
          <ExternalLinkIcon className="size-3.5 shrink-0 text-muted-foreground transition-colors group-hover:text-primary" aria-hidden />
        </a>
      ))}
    </div>
  );
}
