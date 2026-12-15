import type { SignedReceipt } from "./openRouterApi";

/**
 * Keeps signed receipts in this browser so an anchor survives a reload. Only the receipt is stored:
 * no prompt, no reply, and not the salts that open the commitments.
 */
const KEY = "sunroute_receipts_v1";
const LIMIT = 50;

export function loadReceipts(): SignedReceipt[] {
  try {
    const parsed = JSON.parse(window.localStorage.getItem(KEY) ?? "[]");
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

export function saveReceipt(receipt: SignedReceipt) {
  const rest = loadReceipts().filter((r) => r.payload.receipt_id !== receipt.payload.receipt_id);
  try {
    window.localStorage.setItem(KEY, JSON.stringify([receipt, ...rest].slice(0, LIMIT)));
  } catch {
    // Storage full or blocked: the receipt is still shown and can be downloaded.
  }
}
