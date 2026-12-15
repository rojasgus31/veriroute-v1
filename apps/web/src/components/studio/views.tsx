"use client";

import { useState } from "react";
import { CheckIcon, CopyIcon, TriangleAlertIcon } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";
import { Field, PageHeader, PendingButton, TAP } from "./parts";
import { useWalletEnv, type Studio } from "./useStudio";

/* --------------------------------- Account --------------------------------- */

function CopyButton({ value }: { value: string }) {
  const [done, setDone] = useState(false);
  return (
    <Button
      type="button"
      variant="outline"
      aria-label="Copy API key"
      className="size-11 shrink-0 sm:size-9"
      onClick={async () => {
        try {
          await navigator.clipboard.writeText(value);
          setDone(true);
          window.setTimeout(() => setDone(false), 1500);
        } catch { /* clipboard blocked */ }
      }}
    >
      {done ? <CheckIcon /> : <CopyIcon />}
    </Button>
  );
}

function Hint({ children }: { children: React.ReactNode }) {
  return (
    <div role="note" className="flex gap-2 rounded-lg border bg-muted/40 p-3 text-xs leading-relaxed text-muted-foreground">
      <TriangleAlertIcon aria-hidden className="mt-0.5 size-3.5 shrink-0" />
      <div className="grid gap-1">{children}</div>
    </div>
  );
}

export function AccountView({
  s, operatorToken, setOperatorToken,
}: { s: Studio; operatorToken: string; setOperatorToken: (v: string) => void }) {
  const env = useWalletEnv();
  const short = s.wallet ? `${s.wallet.slice(0, 4)}…${s.wallet.slice(-4)}` : null;
  return (
    <div>
      <PageHeader title="Account" description="Your wallet, session and credit balance." />
      <div className="grid max-w-xl gap-4">
        <Card>
          <CardHeader>
            <CardTitle>Wallet</CardTitle>
            <CardDescription>
              Use Solana <span className="font-mono">{s.cluster}</span>. Devnet tokens have no value.
            </CardDescription>
          </CardHeader>
          <CardContent className="grid gap-4 text-sm">
            <div className="grid gap-1">
              <span className="text-xs text-muted-foreground">Connected address</span>
              {s.booting ? (
                <Skeleton className="h-5 w-48" />
              ) : (
                <p className="m-0 break-all font-mono text-xs" title={s.wallet ?? undefined}>
                  {s.wallet ?? "Not connected"}
                </p>
              )}
            </div>
            <div className="grid gap-2 sm:grid-cols-2">
              <PendingButton variant={s.wallet || !env.phantom ? "outline" : "default"} onAction={() => s.connectWallet("phantom")}>
                {env.phantom ? "Connect Phantom" : "Phantom not found"}
              </PendingButton>
              <PendingButton variant="outline" onAction={() => s.connectWallet("solflare")}>
                {env.solflare ? "Connect Solflare" : "Solflare not found"}
              </PendingButton>
            </div>
            {s.wallet && (
              <PendingButton variant="ghost" className="justify-self-start" onAction={() => s.disconnectWallet()}>
                Disconnect {short}
              </PendingButton>
            )}
            {env.braveShadow && (
              <Hint>
                <p className="m-0 font-medium text-foreground">Brave Wallet is blocking Phantom</p>
                <p className="m-0">In Brave, open Settings, then Web3, and set the default Solana wallet to your extension. Reload this page afterwards.</p>
              </Hint>
            )}
            {s.cluster === "devnet" && (
              <Hint>
                <p className="m-0">For Devnet in Phantom, open Settings, then Developer Settings, and turn on Testnet Mode.</p>
              </Hint>
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>Session</CardTitle>
            <CardDescription>The API key is bound to your wallet.</CardDescription>
          </CardHeader>
          <CardContent className="grid gap-4 text-sm">
            <div className="flex items-baseline justify-between gap-3 border-b pb-3">
              <span className="text-muted-foreground">Credit balance</span>
              {s.booting ? <Skeleton className="h-6 w-24" /> : <span className="font-mono text-lg tabular-nums">${s.balanceUsd.toFixed(4)}</span>}
            </div>
            {s.booting ? (
              <Skeleton className="h-11 w-full sm:h-9" />
            ) : s.apiKey ? (
              <Field id="k" label="Your SunRoute API key">
                <div className="flex gap-2">
                  <Input id="k" readOnly value={s.apiKey} className="h-11 min-w-0 flex-1 font-mono sm:h-9" />
                  <CopyButton value={s.apiKey} />
                </div>
              </Field>
            ) : s.demoMode === false ? (
              <>
                <Field id="t" label="Operator token">
                  <Input id="t" type="password" autoComplete="off" className="h-11 sm:h-9" value={operatorToken} onChange={(e) => setOperatorToken(e.target.value)} />
                  <p className="m-0 text-xs text-muted-foreground">The password you set for this gateway, <span className="font-mono">SUNROUTE_OPERATOR_TOKEN</span> in the <span className="font-mono">.env</span> file. Only the operator can start sessions and change provider keys.</p>
                </Field>
                <PendingButton className="justify-self-start" disabled={!s.wallet || !operatorToken} onAction={() => s.startSession(s.wallet, operatorToken)}>
                  Start session
                </PendingButton>
                {!s.wallet && <p className="m-0 text-muted-foreground">Connect a wallet first.</p>}
              </>
            ) : (
              <PendingButton className="justify-self-start" onAction={() => s.startSession(s.wallet)}>
                Start demo session
              </PendingButton>
            )}
          </CardContent>
        </Card>
      </div>
    </div>
  );
}
