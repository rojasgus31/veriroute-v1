export interface ProviderRow {
  provider_id: string;
  name: string;
  trust_score: number;
  canary_breached: boolean;
  ready?: boolean;
}

export const fallbackProviders: ProviderRow[] = [
  { provider_id: "seed_solroute_sandbox", name: "SolRoute Devnet Sandbox", trust_score: 100, canary_breached: false, ready: true },
  { provider_id: "seed_gemini_free", name: "Google Gemini Free Tier", trust_score: 98, canary_breached: false, ready: false },
  { provider_id: "seed_groq_free", name: "Groq LPU Inference", trust_score: 97, canary_breached: false, ready: false },
  { provider_id: "seed_openrouter_free", name: "OpenRouter Free Router", trust_score: 94, canary_breached: false, ready: false },
];

/*
 * Plain-language copy, per PRODUCT.md's voice: "privacy leak check", not "canary trap";
 * "model authenticity", not "deterministic fingerprinting". Numbers stay exact.
 */

export const checks = [
  { title: "Privacy", body: "We hide a private link in a test prompt. If anyone opens it, that provider is removed." },
  { title: "Real model", body: "We ask a question with a known answer. A wrong answer means a different model." },
];

export const faqs = [
  { q: "Do I need a subscription?", a: "No. You pay per request, and a browser session starts with $0.50 of test credit on Solana devnet." },
  { q: "What if an answer stops halfway?", a: "You pay only for what you received. The rest is refunded automatically." },
  { q: "Can I see the results?", a: "Yes. The Truth Board shows each provider's score and any leak we found." },
];

export const journey = [
  { id: "send", label: "You send a prompt", body: "The same way you would send it to OpenAI." },
  { id: "check", label: "We check the provider", body: "It must keep nothing and run the model it advertises." },
  { id: "receipt", label: "You get a receipt", body: "Signed, and charged only for what you received." },
];
