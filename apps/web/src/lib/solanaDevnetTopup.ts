import { getWallets } from "@wallet-standard/app";
import type { Wallet, WalletAccount } from "@wallet-standard/base";

const BASE58_ALPHABET = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

export function encodeBase58(bytes: Uint8Array): string {
  if (bytes.length === 0) return "";
  const digits = [0];
  for (let i = 0; i < bytes.length; i++) {
    let carry = bytes[i];
    for (let j = 0; j < digits.length; j++) {
      carry += digits[j] << 8;
      digits[j] = carry % 58;
      carry = (carry / 58) | 0;
    }
    while (carry > 0) {
      digits.push(carry % 58);
      carry = (carry / 58) | 0;
    }
  }
  let out = "";
  for (let i = 0; i < bytes.length && bytes[i] === 0; i++) {
    out += "1";
  }
  for (let i = digits.length - 1; i >= 0; i--) {
    out += BASE58_ALPHABET[digits[i]];
  }
  return out;
}

function decodeBase64ToBytes(b64: string): Uint8Array {
  const binary = window.atob(b64);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) {
    out[i] = binary.charCodeAt(i);
  }
  return out;
}

interface StandardConnectFeature {
  connect: () => Promise<{ accounts: readonly WalletAccount[] }>;
}

interface SolanaSignAndSendFeature {
  signAndSendTransaction: (input: {
    account: WalletAccount;
    transaction: Uint8Array;
    chain: `solana:${string}`;
    options?: { commitment?: "processed" | "confirmed" | "finalized" };
  }) => Promise<readonly { signature: Uint8Array }[]>;
}

interface InjectedLegacySolana {
  connect: () => Promise<{ publicKey: { toString: () => string } }>;
  request?: (args: {
    method: string;
    params: Record<string, unknown>;
  }) => Promise<{ signature?: string } | string>;
}

function findSolanaStandardWallet(): Wallet | null {
  if (typeof window === "undefined") return null;
  const all = getWallets().get();
  const candidates = all.filter(
    (w) =>
      "solana:signAndSendTransaction" in w.features &&
      (w.chains.some((c) => c.startsWith("solana:")) || w.accounts.length > 0)
  );
  if (candidates.length === 0) return null;
  const preferred = candidates.find(
    (w) =>
      w.name.toLowerCase().includes("phantom") ||
      w.name.toLowerCase().includes("solflare") ||
      w.name.toLowerCase().includes("backpack")
  );
  return preferred || candidates[0];
}

export async function connectSolanaBrowserWallet(): Promise<string> {
  const stdWallet = findSolanaStandardWallet();
  if (stdWallet) {
    let account = stdWallet.accounts[0];
    if (!account && "standard:connect" in stdWallet.features) {
      const connectFeat = stdWallet.features["standard:connect"] as StandardConnectFeature;
      const connected = await connectFeat.connect();
      account = connected.accounts[0] || stdWallet.accounts[0];
    }
    if (account?.address) {
      return account.address;
    }
  }

  const legacy = (window as unknown as { solana?: InjectedLegacySolana }).solana;
  if (legacy) {
    const res = await legacy.connect();
    return res.publicKey.toString();
  }

  throw new Error(
    "No Solana wallet extension detected. Install Phantom or Solflare (or use '+ $2.00 Testnet Sandbox Credit' below)."
  );
}

/** A transaction the gateway built and the wallet still has to sign. */
export interface PreparedTransaction {
  transaction_base64: string;
  message_base58?: string;
  caip2_chain?: string;
}

/**
 * Hands a prepared transaction to the user's wallet to sign and send. Returns the signature.
 * Throws if there is no wallet, it cannot sign, or the user cancels.
 */
export async function signAndSendPrepared(prepared: PreparedTransaction, payerWallet: string): Promise<string> {
  const stdWallet = findSolanaStandardWallet();
  let stdAccount = stdWallet?.accounts.find((a) => a.address === payerWallet);
  // Phantom connected through its legacy interface may expose no wallet-standard
  // accounts until standard:connect runs; populate them instead of falling through.
  if (stdWallet && !stdAccount && "standard:connect" in stdWallet.features) {
    try {
      const connectFeat = stdWallet.features["standard:connect"] as StandardConnectFeature;
      const connected = await connectFeat.connect();
      stdAccount = connected.accounts.find((a) => a.address === payerWallet);
      if (!stdAccount && payerWallet && connected.accounts[0]) {
        throw new Error(
          `The connected wallet account (${connected.accounts[0].address}) does not match this transaction's wallet (${payerWallet}). Switch accounts in Phantom and try again.`
        );
      }
      stdAccount = stdAccount || connected.accounts[0];
    } catch (e) {
      // A mismatch error above is the actionable one; anything else falls through to legacy.
      if (e instanceof Error && e.message.includes("does not match this transaction's wallet")) throw e;
    }
  }
  const legacy = (window as unknown as { solana?: InjectedLegacySolana }).solana;
  const chainId = (prepared.caip2_chain || "solana:devnet") as `solana:${string}`;
  let txSignature = "";

  if (stdWallet && stdAccount && "solana:signAndSendTransaction" in stdWallet.features) {
    const signAndSend = stdWallet.features["solana:signAndSendTransaction"] as SolanaSignAndSendFeature;
    const outputs = await signAndSend.signAndSendTransaction({
      account: stdAccount,
      transaction: decodeBase64ToBytes(String(prepared.transaction_base64)),
      chain: chainId,
      options: { commitment: "confirmed" },
    });
    if (!outputs?.[0]?.signature) {
      throw new Error("Wallet did not return a transaction signature.");
    }
    txSignature = encodeBase58(outputs[0].signature);
  } else if (legacy?.request) {
    const legacyOut = await legacy.request({
      method: "signAndSendTransaction",
      params: { message: String(prepared.message_base58) },
    });
    txSignature = typeof legacyOut === "string" ? legacyOut : String(legacyOut?.signature || "");
  } else {
    throw new Error("Connected wallet does not support standard transaction signing. Try Phantom or Solflare.");
  }

  if (!txSignature) {
    throw new Error("Transaction signing was cancelled or returned an empty signature.");
  }
  return txSignature;
}

export interface DevnetTopupResult {
  txSignature: string;
  payerWallet: string;
  creditedUsd: number;
  newBalanceUsd: number;
  explorerUrl: string;
}

export async function topUpWithDevnetUsdc(params: {
  apiKey: string;
  amountUsd: number;
  preferredWallet?: string | null;
}): Promise<DevnetTopupResult> {
  const amountMicros = Math.round(params.amountUsd * 1_000_000);
  const stdWallet = findSolanaStandardWallet();

  let stdAccount: WalletAccount | undefined;
  let payerWallet = params.preferredWallet || "";

  if (stdWallet) {
    stdAccount =
      (payerWallet ? stdWallet.accounts.find((a) => a.address === payerWallet) : undefined) ||
      stdWallet.accounts[0];
    if (!stdAccount && "standard:connect" in stdWallet.features) {
      const connectFeat = stdWallet.features["standard:connect"] as StandardConnectFeature;
      const connected = await connectFeat.connect();
      stdAccount = connected.accounts[0] || stdWallet.accounts[0];
    }
    if (stdAccount) {
      payerWallet = stdAccount.address;
    }
  }

  const legacy = (window as unknown as { solana?: InjectedLegacySolana }).solana;
  if (!payerWallet && legacy) {
    const res = await legacy.connect();
    payerWallet = res.publicKey.toString();
  }

  if (!payerWallet) {
    throw new Error(
      "No Solana wallet extension detected. Install Phantom or Solflare and enable Devnet, or click '+ $2.00 Testnet Sandbox Credit'."
    );
  }

  const prepRes = await fetch("/v1/credits/x402-prepare", {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      Authorization: `Bearer ${params.apiKey}`,
    },
    body: JSON.stringify({
      payer_wallet: payerWallet,
      amount_micros: amountMicros,
    }),
  });
  const prepJson = await prepRes.json();
  if (!prepRes.ok) {
    throw new Error(
      prepJson?.error?.message || "Failed to prepare Solana Devnet USDC transaction."
    );
  }

  const cluster = String(prepJson.cluster || "devnet");
  const txSignature = await signAndSendPrepared(prepJson, payerWallet);

  const settleRes = await fetch("/v1/credits/x402-settle", {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      Authorization: `Bearer ${params.apiKey}`,
    },
    body: JSON.stringify({
      tx_signature: txSignature,
      min_required_micros: amountMicros,
    }),
  });
  const settleJson = await settleRes.json();
  if (!settleRes.ok) {
    throw new Error(
      settleJson?.error?.message ||
        `Transaction ${txSignature} broadcast, but settlement verification failed.`
    );
  }

  const clusterSuffix = cluster === "mainnet-beta" ? "" : `?cluster=${encodeURIComponent(cluster)}`;
  return {
    txSignature,
    payerWallet,
    creditedUsd: Number(settleJson.credited_micros ?? amountMicros) / 1_000_000,
    newBalanceUsd: Number(settleJson.new_balance_micros ?? amountMicros) / 1_000_000,
    explorerUrl: `https://explorer.solana.com/tx/${encodeURIComponent(txSignature)}${clusterSuffix}`,
  };
}

export async function settleManualUsdcSignature(params: {
  apiKey: string;
  txSignature: string;
}): Promise<DevnetTopupResult> {
  const sig = params.txSignature.trim();
  if (!sig) {
    throw new Error("Paste a confirmed Solana Devnet USDC transaction signature first.");
  }
  const settleRes = await fetch("/v1/credits/x402-settle", {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      Authorization: `Bearer ${params.apiKey}`,
    },
    body: JSON.stringify({
      tx_signature: sig,
      min_required_micros: 1,
    }),
  });
  const settleJson = await settleRes.json();
  if (!settleRes.ok) {
    throw new Error(settleJson?.error?.message || "Could not verify Devnet USDC signature.");
  }
  return {
    txSignature: sig,
    payerWallet: String(settleJson.owner_wallet || ""),
    creditedUsd: Number(settleJson.credited_micros ?? 0) / 1_000_000,
    newBalanceUsd: Number(settleJson.new_balance_micros ?? 0) / 1_000_000,
    explorerUrl: `https://explorer.solana.com/tx/${encodeURIComponent(sig)}?cluster=devnet`,
  };
}

export async function grantTestnetSandboxCredit(params: {
  apiKey: string;
  amountUsd?: number;
}): Promise<{ creditedUsd: number; newBalanceUsd: number }> {
  const amountMicros = Math.round((params.amountUsd ?? 2) * 1_000_000);
  const res = await fetch("/v1/demo/faucet-credit", {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      Authorization: `Bearer ${params.apiKey}`,
    },
    body: JSON.stringify({ amount_micros: amountMicros }),
  });
  const data = await res.json();
  if (!res.ok) {
    throw new Error(data?.error?.message || "Testnet sandbox credit grant failed.");
  }
  return {
    creditedUsd: Number(data.credited_micros ?? amountMicros) / 1_000_000,
    newBalanceUsd: Number(data.balance_usd ?? 0),
  };
}
