import { Card, CardContent } from "@/components/ui/card";
import { cn } from "@/lib/utils";
import type { ChatReceipt } from "../useStudio";

/**
 * The facts the gateway sent with this reply, set as a ledger: a status line on top, then
 * hairline rows. Trust is a number with a thin bar; figures are tabular.
 */
export function ReceiptCard({ receipt }: { receipt: ChatReceipt }) {
  const trust = receipt.trust === null ? null : Math.max(0, Math.min(100, receipt.trust));
  const low = trust !== null && trust < 60;
  return (
    <Card size="sm" className="mt-3 gap-0 py-0">
      <CardContent className="grid gap-0 px-0 text-sm">
        <div className="flex items-center justify-between gap-3 px-4 py-3">
          <span className="flex min-w-0 items-center gap-2 text-xs text-muted-foreground">
            <span aria-hidden className="size-1.5 shrink-0 rounded-full bg-primary" />
            <span className="font-medium text-foreground">Receipt</span>
            <span className="truncate font-mono">{receipt.provider}</span>
          </span>
        </div>

        <dl className="m-0 grid border-t border-border">
          <div className="grid grid-cols-[6rem_minmax(0,1fr)] items-center gap-x-4 border-b border-border px-4 py-2.5">
            <dt className="text-xs text-muted-foreground">Model</dt>
            <dd className="m-0 min-w-0 truncate font-mono text-xs">{receipt.model}</dd>
          </div>

          <div className="grid grid-cols-[6rem_minmax(0,1fr)] items-center gap-x-4 border-b border-border px-4 py-2.5">
            <dt className="text-xs text-muted-foreground">Trust</dt>
            <dd className="m-0 flex min-w-0 items-center gap-3">
              {trust === null ? (
                <span className="text-xs text-muted-foreground">Not reported</span>
              ) : (
                <>
                  <span className="font-mono text-xs tabular-nums">{trust}/100</span>
                  <span aria-hidden className="h-1 w-24 overflow-hidden rounded-full bg-muted">
                    <span
                      className={cn("block h-full rounded-full", low ? "bg-[color:var(--ink-pending)]" : "bg-primary")}
                      style={{ width: `${trust}%` }}
                    />
                  </span>
                </>
              )}
            </dd>
          </div>

          <div className="grid grid-cols-[6rem_minmax(0,1fr)] items-center gap-x-4 px-4 py-2.5">
            <dt className="text-xs text-muted-foreground">Charged</dt>
            <dd className="m-0 font-mono text-xs tabular-nums">${(receipt.chargedMicros / 1e6).toFixed(6)}</dd>
          </div>
        </dl>
      </CardContent>
    </Card>
  );
}
