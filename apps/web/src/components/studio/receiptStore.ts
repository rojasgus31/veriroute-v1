import type { SignedReceipt } from "./openRouterApi";

/**
 * Keeps signed receipts in this browser so an anchor survives a reload. Only the receipt is stored:
 * no prompt, no reply, and not the salts that open the commitments. Newest first, at most 50.
 */
const KEY = "sunroute_receipts_v1";
const LIMIT = 50;

export function listReceipts(): SignedReceipt[] {
  try {
    const parsed = JSON.parse(window.localStorage.getItem(KEY) ?? "[]");
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

function write(receipts: SignedReceipt[]) {
  try {
    window.localStorage.setItem(KEY, JSON.stringify(receipts.slice(0, LIMIT)));
  } catch {
    // Storage full or blocked: the receipt is still shown and can be copied or downloaded.
  }
}

export function saveReceipt(receipt: SignedReceipt) {
  const id = receipt.payload.receipt_id;
  const existing = listReceipts().find((r) => r.payload.receipt_id === id);
  // Saving the same receipt again must not drop an anchor recorded earlier.
  const merged = existing?.anchor_signature && !receipt.anchor_signature
    ? { ...receipt, anchor_signature: existing.anchor_signature }
    : receipt;
  write([merged, ...listReceipts().filter((r) => r.payload.receipt_id !== id)]);
}

export function setAnchorSignature(receiptId: string, signature: string) {
  write(listReceipts().map((r) => (r.payload.receipt_id === receiptId ? { ...r, anchor_signature: signature } : r)));
}

/** The stored receipt as JSON text, or null when it is not stored. */
export function exportReceipt(receiptId: string): string | null {
  const found = listReceipts().find((r) => r.payload.receipt_id === receiptId);
  return found ? JSON.stringify(found, null, 2) : null;
}
