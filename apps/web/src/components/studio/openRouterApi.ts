/** Calls to the gateway's personal OpenRouter endpoints. The key travels only in the Authorization header. */

export type RetentionRoute = "listed" | "degraded" | "none" | "unknown";

export interface OpenRouterModel {
  id: string;
  name: string;
  status: "free" | "paid" | "unknown" | "unsupported" | "retention_unavailable" | "retention_degraded";
  input_per_million: number | null;
  output_per_million: number | null;
  retention_route: RetentionRoute;
  safety_retention: boolean | null;
}

export interface ReplyDetails {
  requested_model: string;
  reported_model: string | null;
  reported_provider: string | null;
  generation_id: string | null;
  prompt_tokens: number | null;
  completion_tokens: number | null;
  latency_ms: number;
  zdr_requested: boolean;
  rate_limit_fallback_from?: string | null;
}

export interface ReceiptFacts {
  zdr_requested: boolean;
  zero_retention_route_listed: boolean | null;
  safety_retention: boolean | null;
  canary_checked_at: number | null;
}

export interface ReceiptPayload {
  schema: string;
  receipt_id: string;
  cluster: string;
  issued_at: number;
  source: string;
  requested_model: string;
  reported_model: string | null;
  reported_provider: string | null;
  generation_id: string | null;
  prompt_tokens: number | null;
  completion_tokens: number | null;
  latency_ms: number;
  privacy: { level: string; facts: ReceiptFacts };
  wallet: string | null;
  authority: "configured" | "dev";
  prompt_commitment: string;
  reply_commitment: string;
}

export interface SignedReceipt {
  payload: ReceiptPayload;
  payload_sha256_hex: string;
  authority_pubkey: string;
  signature_base58: string;
  anchor_signature?: string | null;
  action_signature?: string | null;
}

/** The signed receipt and the two salts that open its commitments. Shown once, never stored by the gateway. */
export interface IssuedReceipt {
  receipt: SignedReceipt;
  prompt_salt_hex: string;
  reply_salt_hex: string;
}

export const PRIVACY_SETTING = "sunroute_openrouter_zdr";

export async function openRouterRequest<T>(
  action: "models" | "models?zdr=true" | "chat",
  key: string,
  body?: object,
): Promise<T> {
  const response = await fetch(`/v1/studio/openrouter/${action}`, {
    method: body ? "POST" : "GET",
    cache: "no-store",
    headers: {
      Authorization: `Bearer ${key}`,
      ...(body && { "Content-Type": "application/json" }),
    },
    body: body && JSON.stringify(body),
  });
  const data = await response.json().catch(() => null);
  if (!response.ok || !data) {
    const message = data?.error?.message;
    throw new Error(typeof message === "string" ? message : `OpenRouter request failed (${response.status})`);
  }
  return data as T;
}

export async function fetchModels(key: string, strict: boolean): Promise<OpenRouterModel[]> {
  const result = await openRouterRequest<{ data: OpenRouterModel[] }>(strict ? "models?zdr=true" : "models", key);
  return result.data;
}

/** What each route badge says. Each one is a fact OpenRouter reported, never a guarantee. */
export function routeBadge(model: OpenRouterModel): { label: string; tone: "good" | "warn" | "muted" } {
  if (model.retention_route === "listed") {
    return model.safety_retention
      ? { label: "Zero-retention route listed · may keep for abuse checks", tone: "warn" }
      : { label: "Zero-retention route listed", tone: "good" };
  }
  if (model.retention_route === "degraded") return { label: "Zero-retention route is down", tone: "warn" };
  if (model.retention_route === "none") return { label: "No zero-retention route listed", tone: "muted" };
  return { label: "Route not checked", tone: "muted" };
}
