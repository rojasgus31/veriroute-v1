import type { IssuedReceipt, SignedReceipt } from "./openRouterApi";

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
  // Saving the same receipt again must not drop an anchor or action signature recorded earlier.
  const merged: SignedReceipt = {
    ...receipt,
    anchor_signature: receipt.anchor_signature ?? existing?.anchor_signature ?? null,
    action_signature: receipt.action_signature ?? existing?.action_signature ?? null,
  };
  write([merged, ...listReceipts().filter((r) => r.payload.receipt_id !== id)]);
}

/** Records the linked wallet-action signature. A receipt that is not stored yet is saved with it. */
export function setActionSignature(receipt: SignedReceipt, signature: string): boolean {
  const id = receipt.payload.receipt_id;
  const stored = listReceipts();
  const next = { ...(stored.find((r) => r.payload.receipt_id === id) ?? receipt), action_signature: signature };
  write([next, ...stored.filter((r) => r.payload.receipt_id !== id)]);
  return listReceipts().some((r) => r.payload.receipt_id === id && r.action_signature === signature);
}

/** Records the anchor. A receipt that is not stored yet is saved with the signature. Returns whether it was saved. */
export function setAnchorSignature(receipt: SignedReceipt, signature: string): boolean {
  const id = receipt.payload.receipt_id;
  const stored = listReceipts();
  const next = { ...(stored.find((r) => r.payload.receipt_id === id) ?? receipt), anchor_signature: signature };
  write([next, ...stored.filter((r) => r.payload.receipt_id !== id)]);
  return listReceipts().some((r) => r.payload.receipt_id === id && r.anchor_signature === signature);
}

/** The one export shape: the receipt and the two salts that open its commitments. */
export function exportIssued(issued: IssuedReceipt, receipt: SignedReceipt = issued.receipt): string {
  return JSON.stringify({ ...issued, receipt }, null, 2);
}

/** The stored receipt as JSON text, or null when it is not stored. */
export function exportReceipt(receiptId: string): string | null {
  const found = listReceipts().find((r) => r.payload.receipt_id === receiptId);
  return found ? JSON.stringify(found, null, 2) : null;
}
