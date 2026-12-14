export interface ProviderRow {
  provider_id: string;
  name: string;
  trust_score: number;
  canary_breached: boolean;
  ready?: boolean;
}

export const fallbackProviders: ProviderRow[] = [
  { provider_id: "seed_sunroute_sandbox", name: "SunRoute Devnet Sandbox", trust_score: 100, canary_breached: false, ready: true },
  { provider_id: "seed_gemini_free", name: "Google Gemini Free Tier", trust_score: 98, canary_breached: false, ready: false },
  { provider_id: "seed_groq_free", name: "Groq LPU Inference", trust_score: 97, canary_breached: false, ready: false },
  { provider_id: "seed_openrouter_free", name: "OpenRouter Free Router", trust_score: 94, canary_breached: false, ready: false },
];

/*
 * Plain-language copy, per PRODUCT.md's voice: "privacy leak check", not "canary trap";
 * "model authenticity", not "deterministic fingerprinting". Numbers stay exact.
 */

export const checks = [
  { title: "Privacy", body: "We hide a single-use private link in a test prompt. If any logging scraper opens it, that provider drops to 0/100 and is removed." },
  { title: "Real model", body: "We send a freshly generated math and prime challenge never shown in the prompt. Swapped or degraded weights fail and lose 35 points." },
];

export const faqs = [
  { q: "Do I need a subscription?", a: "No. You pay per token in USDC via x402 or Solana Payment Channels, and every browser session starts with $0.50 of Devnet USDC test credit." },
  { q: "What if an answer stops halfway?", a: "You pay only for the tokens you received. Unused holds refund 100% automatically." },
  { q: "How do open-source model creators get paid?", a: "Any fine-tuned model listed with a creator wallet (including our upcoming sunroute/solana-alpha-9b and sunroute/solana-coder-9b models) earns an automatic 5% micro-USD royalty on every request." },
  { q: "Can I verify every response?", a: "Yes. Every completion carries an Ed25519 Solana signature header, and the Truth Board publishes signed honesty receipts for every provider." },
];

export const journey = [
  { id: "send", label: "You send a prompt", body: "The same way you would send it to OpenAI." },
  { id: "check", label: "We check the provider", body: "It must keep nothing and solve rotating model-honesty challenges." },
  { id: "receipt", label: "You get a signed receipt", body: "Ed25519-signed per response, splitting micro-USD cleanly to GPUs and open-model authors." },
];
