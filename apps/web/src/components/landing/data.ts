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
  {
    title: "Catches providers that keep your prompts",
    body: "We hide a private tracer link inside a test prompt. Only we know that link, so if anyone ever opens it, that provider kept or passed on your text. One hit drops it to 0 and it stops getting traffic.",
    label: "Privacy leak check",
  },
  {
    title: "Catches a cheaper model in disguise",
    body: "We ask a fixed question whose exact answer we already know. If the reply does not match, the provider is not running the model it advertises, and we take it out of the pool.",
    label: "Model authenticity check",
  },
  {
    title: "Charges per request, not per month",
    body: "There is no subscription. We set aside the most a request could cost, then refund whatever it did not use once the answer is finished.",
    label: "Billing",
  },
  {
    title: "Works inside Cursor and Claude",
    body: "Point any OpenAI-compatible SDK at the endpoint, or run the local server and call the same checked providers from your editor.",
    label: "Setup",
  },
];

export const faqs = [
  {
    q: "How do you know if a provider keeps my prompts?",
    a: "We send test prompts with a private link hidden inside. The link is unique and we are the only ones who know it, so nothing should ever open it. If something does, that provider kept or shared the prompt, and its score drops to 0.",
  },
  {
    q: "Do I need a subscription?",
    a: "No. A browser session starts with $0.50 of test credit on Solana devnet, and real usage is charged per request instead of monthly.",
  },
  {
    q: "What happens if an answer stops halfway?",
    a: "You are only charged for what you received. We set aside the maximum cost before the answer starts and refund the rest automatically, including when a connection drops.",
  },
  {
    q: "Can I see the results for myself?",
    a: "Yes. The Truth Board shows each provider's current score and whether a leak has been found, so you do not have to take our word for it.",
  },
];

/** The five beats of the pinned request journey. */
export const journey = [
  {
    id: "arrive",
    label: "Your request arrives",
    body: "You send a prompt exactly the way you would send it to OpenAI. Nothing in your code changes.",
  },
  {
    id: "leak",
    label: "We check for prompt leaks",
    body: "A private tracer goes in alongside your prompt. If it is ever opened, the provider kept your text.",
  },
  {
    id: "model",
    label: "We check the model is real",
    body: "A fixed question with a known answer proves the provider is running the model it advertises.",
  },
  {
    id: "route",
    label: "It goes to a provider that passed",
    body: "Only providers that cleared both checks are allowed to answer your request.",
  },
  {
    id: "receipt",
    label: "You get a signed receipt",
    body: "The result is signed and shareable, and you are charged for the tokens you actually received.",
  },
];
