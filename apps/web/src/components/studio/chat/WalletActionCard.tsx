"use client";

import { useEffect, useRef, useState } from "react";
import { ShieldCheckIcon } from "lucide-react";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Table, TableBody, TableCell, TableRow } from "@/components/ui/table";
import { connectSolanaBrowserWallet, signAndSendPrepared } from "@/lib/solanaDevnetTopup";
import { PendingButton, TAP } from "../parts";
import type { WalletAction } from "../useStudio";

const EXPLORER = (sig: string) =>
  `https://explorer.solana.com/tx/${encodeURIComponent(sig)}?cluster=devnet`;

function Row({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="grid grid-cols-[8rem_minmax(0,1fr)] items-baseline gap-x-4 border-b border-border px-4 py-2.5 last:border-b-0">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className="m-0 min-w-0 break-words text-sm">{children}</dd>
    </div>
  );
}

async function post<T>(path: string, body: object): Promise<T> {
  const response = await fetch(path, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  const data = await response.json().catch(() => null);
  if (!response.ok || !data) {
    const message = data?.error?.message;
    throw new Error(typeof message === "string" ? message : `Request failed (${response.status})`);
  }
  return data as T;
}

function isRetryableError(message: string): boolean {
  const lower = message.toLowerCase();
  return lower.includes("blockhash") || lower.includes("expired") || lower.includes("not found");
}

/**
 * Renders a wallet action returned by the gateway: a read-only result, a signable proposal,
 * or a blocked/rejected outcome. Never presents model text as fact about the action; the
 * summary and amounts come from the gateway-validated intent only.
 */
export function WalletActionCard({
  action,
  wallet,
  onResult,
}: {
  action: WalletAction;
  wallet: string | null;
  /** Called with the transaction signature once the user approves and signs. */
  onResult?: (signature: string) => void;
}) {
  const [actionState, setActionState] = useState<WalletAction>(action);
  const [status, setStatus] = useState<"idle" | "signing" | "signed" | "cancelled">("idle");
  const [error, setError] = useState("");
  const [signature, setSignature] = useState<string | null>(null);
  const [connectedAddress, setConnectedAddress] = useState<string | null>(null);
  const refreshedRef = useRef(false);

  const proposal = actionState.type === "proposal" ? actionState : null;
  const remaining = proposal
    ? Math.max(0, proposal.expires_at - Math.floor(Date.now() / 1000))
    : 0;
  const expired = !!proposal && remaining <= 0;
  const effectiveWallet = wallet ?? connectedAddress;
  const connected = !!effectiveWallet;
  const walletMismatch = !!effectiveWallet && !!proposal && proposal.fee_payer !== effectiveWallet;

  async function connectPhantom(): Promise<void> {
    setError("");
    try {
      const addr = await connectSolanaBrowserWallet();
      setConnectedAddress(addr);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Could not connect the wallet.");
    }
  }

  async function refreshAction(): Promise<void> {
    if (!effectiveWallet || !proposal) return;
    setError("");
    try {
      const next = await post<WalletAction>("/v1/wallet-actions/refresh", {
        token: proposal.token,
        wallet: effectiveWallet,
      });
      refreshedRef.current = true;
      setActionState(next);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Could not refresh the preview.");
    }
  }

  // Countdown to expiry; when it expires without a signature, offer a refresh once.
  useEffect(() => {
    if (!proposal || expired || status !== "idle") return undefined;
    const t = window.setInterval(() => {
      if (Math.floor(Date.now() / 1000) >= proposal.expires_at) {
        window.clearInterval(t);
        if (!refreshedRef.current) void refreshAction();
      }
    }, 1000);
    return () => window.clearInterval(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [proposal, expired, status]);

  async function approve() {
    if (!effectiveWallet || !proposal || status === "signing") return;
    setError("");
    setStatus("signing");
    try {
      const sig = await signAndSendPrepared(
        {
          transaction_base64: proposal.transaction_base64,
          message_base58: proposal.message_base58 ?? undefined,
          caip2_chain: proposal.caip2_chain,
        },
        effectiveWallet,
      );
      setSignature(sig);
      setStatus("signed");
      onResult?.(sig);
    } catch (e) {
      const message = e instanceof Error ? e.message : "Signing failed";
      setStatus("idle");
      if (!refreshedRef.current && isRetryableError(message)) {
        refreshedRef.current = true;
        try {
          const next = await post<WalletAction>("/v1/wallet-actions/refresh", {
            token: proposal.token,
            wallet: effectiveWallet,
          });
          setActionState(next);
          setError("The transaction expired; a fresh preview is ready below. Review and approve again.");
        } catch (e2) {
          setError(e2 instanceof Error ? e2.message : "Could not refresh the preview. Please try again.");
        }
        return;
      }
      setError(message);
    }
  }

  if (actionState.type === "read") {
    return (
      <Card className="mt-3">
        <CardHeader>
          <CardTitle>Read from devnet by SunRoute</CardTitle>
          <CardDescription className="text-xs">{actionState.title}</CardDescription>
        </CardHeader>
        <CardContent>
          <Table>
            <TableBody>
              {actionState.rows.map(([label, value], i) => (
                <TableRow key={i}>
                  <TableCell className="text-xs text-muted-foreground">{label}</TableCell>
                  <TableCell className="text-xs font-mono text-foreground">{value}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </CardContent>
      </Card>
    );
  }

  if (actionState.type === "blocked" || actionState.type === "rejected") {
    return (
      <Card className="mt-3">
        <CardContent className="p-4">
          <Alert variant="destructive">
            <AlertTitle>{actionState.reason}</AlertTitle>
            <AlertDescription>Nothing was sent. Nothing was signed.</AlertDescription>
          </Alert>
        </CardContent>
      </Card>
    );
  }

  if (status === "cancelled") {
    return (
      <Card className="mt-3">
        <CardContent className="p-4 text-sm text-muted-foreground">
          Cancelled — nothing was signed.
        </CardContent>
      </Card>
    );
  }

  const p = proposal!;
  const feePayerShort = `${p.fee_payer.slice(0, 4)}…${p.fee_payer.slice(-4)}`;
  const remainingText = expired ? "Expired — refresh below." : `Expires in ${remaining}s`;

  return (
    <Card className="mt-3">
      <CardHeader>
        <CardTitle>Proposed by the model</CardTitle>
        <CardDescription className="text-xs">{p.summary}</CardDescription>
      </CardHeader>
      <CardContent className="grid gap-3">
        <Row label="Action"><span className="font-mono text-xs">{p.kind}</span></Row>
        {p.to && (
          <Row label="Recipient">
            <span className="font-mono text-xs break-all">{p.to}</span>
          </Row>
        )}
        <Row label="Amount"><span className="font-mono text-xs">{p.amount_display}</span></Row>
        <Row label="Fee payer">
          <span className="font-mono text-xs">{feePayerShort}</span>{" "}
          <span className="ml-2 text-xs text-muted-foreground">(you)</span>
        </Row>
        {!!p.extra_rent_lamports && (
          <Row label="Extra rent (token account)">
            <span className="font-mono text-xs">{p.extra_rent_lamports.toLocaleString()} lamports</span>
          </Row>
        )}
        {p.payer_lamports_change !== undefined && p.payer_lamports_change !== null && (
          <Row label="Simulated SOL change (fee payer)">
            <span className={`font-mono text-xs ${p.payer_lamports_change >= 0 ? "text-muted-foreground" : "text-destructive"}`}>
              {p.payer_lamports_change >= 0 ? "+" : ""}{p.payer_lamports_change.toLocaleString()} lamports
            </span>
          </Row>
        )}
        <Row label="Status">
          <span
            className={`font-mono text-xs ${
              expired ? "text-destructive" : status === "signed" ? "text-muted-foreground" : ""
            }`}
          >
            {expired ? remainingText : status === "signed" ? "Signed" : remainingText}
          </span>
        </Row>

        {p.simulation_logs.length > 0 && (
          <details className="border border-border rounded-md">
            <summary className="cursor-pointer px-3 py-2 text-xs font-medium text-muted-foreground">
              Simulation logs ({p.simulation_logs.length})
            </summary>
            <div className="px-3 pb-3">
              <pre className="text-[10px] font-mono text-muted-foreground overflow-x-auto whitespace-pre-wrap break-all">
                {p.simulation_logs.join("\n")}
              </pre>
            </div>
          </details>
        )}

        {status === "signed" && signature && (
          <div className="border border-border rounded-md p-3 bg-muted/50" role="status">
            <Row label="Signed">
              <ShieldCheckIcon className="size-4 text-primary" aria-hidden />
              <span className="ml-2 font-mono text-xs break-all">{signature}</span>
            </Row>
            <Row label="Transaction">
              <a
                className="font-mono text-xs underline break-all"
                target="_blank"
                rel="noreferrer"
                href={EXPLORER(signature)}
              >
                View on Solana Explorer
              </a>
            </Row>
          </div>
        )}

        {status !== "signed" && (
          <div className="flex flex-wrap gap-2">
            <PendingButton
              variant="destructive"
              className={TAP}
              pendingLabel="Waiting for wallet"
              disabled={!connected || walletMismatch || expired || status === "signing"}
              onAction={approve}
            >
              Approve and sign
            </PendingButton>
            <Button variant="outline" className={TAP} disabled={status === "signing"} onClick={() => setStatus("cancelled")}>
              Cancel
            </Button>
          </div>
        )}

        {!connected && status !== "signed" && (
          <div className="flex flex-wrap items-center gap-2 pt-1">
            <PendingButton variant="outline" size="sm" className={TAP} pendingLabel="Connecting" onAction={connectPhantom}>
              Connect Phantom
            </PendingButton>
            <span className="text-xs text-muted-foreground">Connect the wallet that will sign this transaction.</span>
          </div>
        )}
        {walletMismatch && (
          <p role="alert" className="m-0 pt-1 text-xs text-destructive">
            The connected account differs from this transaction's wallet. Switch accounts in Phantom, or cancel and send again.
          </p>
        )}

        {expired && status !== "signed" && (
          <Button variant="outline" size="sm" className={TAP} disabled={status === "signing"} onClick={() => void refreshAction()}>
            Refresh preview
          </Button>
        )}

        {error && (
          <Alert variant="destructive" className="mt-3">
            <AlertTitle>Could not sign</AlertTitle>
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        )}
      </CardContent>
    </Card>
  );
}

export default WalletActionCard;
