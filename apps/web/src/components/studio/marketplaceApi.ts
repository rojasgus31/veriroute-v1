export class MarketplaceError extends Error {
  constructor(message: string, readonly status: number) { super(message); }
}

export type Session = { api_key: string; expires_at: number };
export type Listing = {
  id: string;
  owned_by: string;
  model_slug: string;
  provider_name: string;
  price_basis: "provider_declared_free" | "verified_free";
  observed_requests: number;
  observed_completed: number;
  observation_window_secs: number;
};

export const SESSION_STORAGE = "sunroute_marketplace_session";

export function savedSession(): Session | null {
  try {
    const saved = JSON.parse(window.sessionStorage.getItem(SESSION_STORAGE) || "null") as Session | null;
    return saved && saved.expires_at > Date.now() / 1000 ? saved : null;
  } catch {
    window.sessionStorage.removeItem(SESSION_STORAGE);
    return null;
  }
}

export function clearSession() {
  window.sessionStorage.removeItem(SESSION_STORAGE);
}

/** The stored free session, or a new one. A free session needs no wallet. */
export async function startMarketplaceSession(): Promise<Session> {
  const existing = savedSession();
  if (existing) return existing;
  const next = await marketplaceApi<Session>("sessions", { method: "POST" });
  window.sessionStorage.setItem(SESSION_STORAGE, JSON.stringify(next));
  return next;
}

export async function marketplaceApi<T>(
  path: string,
  options: { token?: string; method?: string; body?: unknown } = {},
): Promise<T> {
  const res = await fetch(`/v1/marketplace/${path}`, {
    method: options.method,
    headers: {
      ...(options.token ? { Authorization: `Bearer ${options.token}` } : {}),
      ...(options.body !== undefined ? { "Content-Type": "application/json" } : {}),
    },
    body: options.body === undefined ? undefined : JSON.stringify(options.body),
    cache: "no-store",
  });
  if (res.status === 204) return undefined as T;
  const result = await res.json().catch(() => null);
  if (!res.ok || !result) {
    throw new MarketplaceError(result?.error?.message || `Marketplace request failed (${res.status})`, res.status);
  }
  return result as T;
}
