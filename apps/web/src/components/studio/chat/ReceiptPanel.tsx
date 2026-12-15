"use client";

import { createContext, useContext, useEffect, useRef, useState } from "react";
import { CopyIcon, DownloadIcon, ShieldCheckIcon } from "lucide-react";
import { Button } from "@/components/ui/button";
import { signAndSendPrepared } from "@/lib/solanaDevnetTopup";
import { PendingButton, TAP } from "../parts";
import type { IssuedReceipt, ReplyDetails, SignedReceipt } from "../openRouterApi";
import { exportIssued, listReceipts, saveReceipt, setAnchorSignature } from "../receiptStore";

/** The wallet the user connected in Studio, if any. Anchoring is signed by it. */
export const ReceiptWalletContext = createContext<string | null>(null);

interface Checks {
  digest: boolean;
  signature: boolean;
  authority: "configured" | "dev" | "unknown";
  issuer: { pubkey: string; is_this_gateway: boolean };
  anchor: { state: string; signer: string | null; slot: number | null; unbound: boolean };
}

const ANCHOR_TEXT: Record<string, string> = {
  not_anchored: "Not anchored",
  verified: "Anchored on devnet; memo and signer match",
  memo_mismatch: "The transaction's memo does not match this receipt",
  signer_mismatch: "Anchored by a different wallet than the receipt names",
  failed_transaction: "The anchor transaction failed",
  not_found: "Transaction not found on devnet yet",
  unreadable_transaction: "The anchor transaction could not be read",
  rpc_unavailable: "Devnet could not be reached; try again",
};

const LEVEL_TEXT: Record<string, string> = {
  retention_routing_not_requested: "Retention routing not requested",
  retention_routing_requested_route_listed: "Retention routing requested; a route was listed",
  canary_checked: "A clean canary check in the last 24 hours",
  unverified: "Unverified",
};

const short = (v: string, n = 6) => (v.length > 2 * n + 1 ? `${v.slice(0, n)}…${v.slice(-n)}` : v);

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

/**
 * What OpenRouter reported for one reply, and the signed receipt the gateway issued for it.
 * Nothing here says the prompt was or was not retained: those are claims, named as such.
 */
export function ReceiptPanel({ issued, details }: { issued: IssuedReceipt; details: ReplyDetails }) {
  const connected = useContext(ReceiptWalletContext);
  const [receipt, setReceipt] = useState<SignedReceipt>(() => {
    const stored = listReceipts().find((r) => r.payload.receipt_id === issued.receipt.payload.receipt_id);
    return {
      ...issued.receipt,
      anchor_signature: issued.receipt.anchor_signature ?? stored?.anchor_signature ?? null,
      action_signature: issued.receipt.action_signature ?? stored?.action_signature ?? null,
    };
  });
  const [checks, setChecks] = useState<Checks | null>(null);
  const [error, setError] = useState("");
  const [copied, setCopied] = useState(false);
  const copyTimer = useRef<number | undefined>(undefined);
  const { payload } = receipt;
  const facts = payload.privacy.facts;
  const wallet = payload.wallet ?? connected;
  const needsWallet = !connected;
  const wrongWallet = !!payload.wallet && !!connected && payload.wallet !== connected;

  async function verify(current: SignedReceipt) {
    const result = await post<{ checks: Checks }>("/v1/receipts/verify", { receipt: current });
    setChecks(result.checks);
  }

  async function runVerify() {
    setError("");
    try {
      await verify(receipt);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Could not verify the receipt");
    }
  }

  async function anchor() {
    setError("");
    if (!wallet) {
      return;
    }
    try {
      const prepared = await post<{ transaction_base64: string; caip2_chain: string }>("/v1/receipts/anchor", { receipt, wallet });
      const signature = await signAndSendPrepared(prepared, wallet);
      const next = { ...receipt, anchor_signature: signature };
      setReceipt(next);
      setAnchorSignature(next, signature);
      await verify(next).catch(() => undefined);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Could not anchor the receipt");
    }
  }

  const exported = () => exportIssued(issued, receipt);

  async function copy() {
    setError("");
    try {
      await navigator.clipboard.writeText(exported());
      setCopied(true);
      window.clearTimeout(copyTimer.current);
      copyTimer.current = window.setTimeout(() => setCopied(false), 2000);
    } catch {
      setError("Could not copy to the clipboard. Use Download instead.");
    }
  }

  function download() {
    const blob = new Blob([exported()], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = `${payload.receipt_id}.json`;
    link.click();
    URL.revokeObjectURL(url);
  }

  // Save on first view so an anchor can be re-checked after a reload (saveReceipt keeps an earlier anchor).
  useEffect(() => { saveReceipt(issued.receipt); }, [issued.receipt]);
  useEffect(() => () => window.clearTimeout(copyTimer.current), []);

  return (
    <details className="mt-3 rounded-xl border border-border bg-card text-sm">
      <summary className="flex min-h-11 cursor-pointer items-center gap-2 px-4 py-2.5 font-medium">
        <ShieldCheckIcon className="size-4 text-primary" aria-hidden />
        Receipt · {details.latency_ms} ms upstream
        {details.rate_limit_fallback_from && (
          <span className="ml-auto rounded bg-muted px-2 py-0.5 text-xs font-normal text-muted-foreground">
            Fallback → {details.reported_model ?? "backup free model"}
          </span>
        )}
      </summary>
      <dl className="m-0 border-t border-border">
        <Row label="Requested model"><span className="font-mono">{details.requested_model}</span></Row>
        <Row label="Reported model">
          {details.reported_model ?? "Not reported"}
          {details.rate_limit_fallback_from && (
            <span className="block text-xs text-muted-foreground">
              Routed to this free model automatically because {details.rate_limit_fallback_from} was rate-limited upstream.
            </span>
          )}
        </Row>
        <Row label="Reported provider">{details.reported_provider ?? "Not reported"}</Row>
        <Row label="Tokens reported">{details.prompt_tokens ?? "—"} in / {details.completion_tokens ?? "—"} out</Row>
        <Row label="Privacy">
          {LEVEL_TEXT[payload.privacy.level] ?? payload.privacy.level}
          <span className="block text-xs text-muted-foreground">
            {payload.source === "marketplace_declared" ? (
              <>
                {facts.zdr_requested
                  ? "This request asked for a provider that declares zero retention."
                  : "This request did not ask for a provider that declares zero retention."}
                {facts.canary_checked_at
                  ? " A clean SunRoute canary check ran for this provider and model in the last 24 hours."
                  : " No recent SunRoute canary check was recorded for this provider and model."}
                {" "}The provider's retention is its own declaration.
              </>
            ) : (
              <>
                {facts.zdr_requested ? "Strict mode asked OpenRouter to restrict the route." : "Standard mode did not ask for retention routing."}
                {facts.zero_retention_route_listed === true && " OpenRouter lists a zero-retention route for this model."}
                {facts.safety_retention && " That route may keep prompts to prevent abuse."}
              </>
            )}
            {" "}Not proof the prompt was or was not stored.
          </span>
        </Row>
        <Row label="Signed by">
          <span className="font-mono">{short(receipt.authority_pubkey)}</span>
          {payload.authority === "dev" && <span className="ml-2 rounded bg-muted px-1.5 py-0.5 text-xs">Development key — not production-signed</span>}
        </Row>
        <Row label="Digest"><span className="font-mono">{short(receipt.payload_sha256_hex, 10)}</span></Row>
        {receipt.anchor_signature && (
          <Row label="Anchor">
            <a className="font-mono underline" target="_blank" rel="noreferrer"
              href={`https://explorer.solana.com/tx/${encodeURIComponent(receipt.anchor_signature)}?cluster=devnet`}>
              {short(receipt.anchor_signature, 8)}
            </a>
          </Row>
        )}
        {receipt.action_signature && (
          <Row label="Wallet action">
            <a className="font-mono underline" target="_blank" rel="noreferrer"
              href={`https://explorer.solana.com/tx/${encodeURIComponent(receipt.action_signature)}?cluster=devnet`}>
              {short(receipt.action_signature, 8)}
            </a>
          </Row>
        )}
      </dl>

      {checks && (
        <ul className="m-0 grid list-none gap-1 border-t border-border px-4 py-3 text-sm" aria-label="Verification">
          <li>{checks.digest ? "✓" : "✗"} Digest matches the receipt contents</li>
          <li>{checks.signature ? "✓" : "✗"} Signature is valid for the signer key</li>
          <li>{checks.issuer.is_this_gateway ? "✓" : "✗"} Signer is this gateway</li>
          {checks.authority === "dev" && <li>⚠ Development key — not production-signed</li>}
          <li>
            {checks.anchor.state === "verified" ? "✓" : checks.anchor.state === "not_anchored" ? "–" : "✗"}{" "}
            {ANCHOR_TEXT[checks.anchor.state] ?? checks.anchor.state}
            {checks.anchor.unbound && checks.anchor.state === "verified" && " (receipt names no wallet, so the signer is not bound)"}
          </li>
        </ul>
      )}
      {error && <p role="alert" className="m-0 border-t border-border px-4 py-3 text-sm text-destructive">{error}</p>}

      <div className="flex flex-wrap gap-2 border-t border-border px-4 py-3">
        <PendingButton variant="outline" className={TAP} pendingLabel="Checking" onAction={runVerify}>Verify</PendingButton>
        {!receipt.anchor_signature && connected && (
          <PendingButton variant="outline" className={TAP} pendingLabel="Waiting for wallet" onAction={anchor} disabled={wrongWallet}>
            Anchor on devnet
          </PendingButton>
        )}
        <Button variant="ghost" className={TAP} onClick={() => void copy()}><CopyIcon /> {copied ? "Copied" : "Copy receipt JSON"}</Button>
        <Button variant="ghost" className={TAP} onClick={download}><DownloadIcon /> Download</Button>
      </div>
      {!receipt.anchor_signature && needsWallet && <p className="m-0 px-4 pb-3 text-xs text-muted-foreground">{payload.wallet ? "Connect this wallet to anchor." : "Connect a wallet to anchor."}</p>}
      {wrongWallet && <p className="m-0 px-4 pb-3 text-xs text-muted-foreground">This receipt names a different wallet than the one connected.</p>}
    </details>
  );
}
