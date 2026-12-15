"use client";

import { useState } from "react";
import { Loader2Icon } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { cn } from "@/lib/utils";

/** 44px tap target on touch widths, compact from sm up. */
export const TAP = "h-11 sm:h-9";

export function Spinner({ className }: { className?: string }) {
  return <Loader2Icon aria-hidden className={cn("size-4 animate-spin", className)} />;
}

/**
 * A button whose label swaps to a spinner and a pending word while busy. Both labels share one
 * grid cell, so the button keeps its width and nothing shifts when the state changes.
 */
export function ActionButton({
  pending, pendingLabel, children, className, disabled, ...rest
}: React.ComponentProps<typeof Button> & { pending?: boolean; pendingLabel?: string }) {
  return (
    <Button
      {...rest}
      className={cn(TAP, className)}
      disabled={disabled || pending}
      aria-busy={pending || undefined}
    >
      <span className="grid place-items-center">
        <span
          className={cn(
            "col-start-1 row-start-1 inline-flex items-center gap-2 transition-[opacity,transform] duration-200 ease-out",
            pending ? "-translate-y-1 opacity-0" : "translate-y-0 opacity-100"
          )}
        >
          {children}
        </span>
        <span
          aria-hidden={!pending}
          className={cn(
            "col-start-1 row-start-1 inline-flex items-center gap-2 transition-[opacity,transform] duration-200 ease-out",
            pending ? "translate-y-0 opacity-100" : "translate-y-1 opacity-0"
          )}
        >
          <Spinner />
          {pendingLabel ?? "Working"}
        </span>
      </span>
    </Button>
  );
}

/** Runs an async handler and shows the animated pending state until it settles. */
export function PendingButton({
  onAction, pendingLabel, children, disabled, className, ...rest
}: Omit<React.ComponentProps<typeof Button>, "onClick"> & { onAction: () => Promise<unknown> | void; pendingLabel?: string }) {
  const [pending, setPending] = useState(false);
  return (
    <ActionButton
      {...rest}
      pending={pending}
      pendingLabel={pendingLabel}
      disabled={disabled}
      className={className}
      onClick={async () => {
        setPending(true);
        try { await onAction(); } finally { setPending(false); }
      }}
    >
      {children}
    </ActionButton>
  );
}

export function Field({ id, label, hint, children }: { id: string; label: string; hint?: string; children: React.ReactNode }) {
  return (
    <div className="grid gap-1.5">
      <Label htmlFor={id}>{label}</Label>
      {children}
      {hint && <p className="m-0 text-xs text-muted-foreground">{hint}</p>}
    </div>
  );
}

export function EmptyState({
  icon: Icon, title, children, action,
}: { icon: React.ComponentType<{ className?: string }>; title: string; children?: React.ReactNode; action?: React.ReactNode }) {
  return (
    <div className="grid justify-items-center gap-3 rounded-xl border border-dashed px-6 py-10 text-center">
      <span className="grid size-10 place-items-center rounded-lg bg-muted text-muted-foreground">
        <Icon className="size-5" />
      </span>
      <div className="grid gap-1">
        <p className="m-0 text-sm font-medium">{title}</p>
        {children && <p className="m-0 max-w-sm text-sm text-muted-foreground">{children}</p>}
      </div>
      {action}
    </div>
  );
}

export function PageHeader({ title, description, action }: { title: string; description: string; action?: React.ReactNode }) {
  return (
    <div className="mb-5 flex items-start justify-between gap-4">
      <div className="grid min-w-0 gap-1">
        <h1 className="m-0 text-xl font-medium tracking-tight">{title}</h1>
        <p className="m-0 text-sm text-muted-foreground">{description}</p>
      </div>
      {action}
    </div>
  );
}
