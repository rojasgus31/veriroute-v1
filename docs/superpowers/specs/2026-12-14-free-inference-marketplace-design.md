# Free inference marketplace

Status: draft for review. Paid marketplace design is deferred until the free marketplace is complete.

## Purpose and scope

Let developers discover, compare and use free inference while letting providers list and operate free models. SolRoute routes requests and presents the evidence it actually has; it does not claim that an audit proves a provider never stores prompts.

The first release supports free inference only. It must not imply that a provider has been paid or that a transaction occurred on Solana when it has not. The existing paid accounting is not a substitute for a payout. A separate paid-marketplace spec will follow completion of this scope.

## Current state and gaps

- The gateway lists models with provider, price, latency and trust fields. The Studio lists provider readiness and trust separately, without a complete model-by-model comparison.
- The local setup previously inspected had one OpenRouter provider and manually added free models. Those database entries are not a durable catalog or proof that other independent providers are available.
- Provider checks and audit receipts exist, and the gateway exposes an evidence endpoint. Chat displays request information, but a durable, independently verifiable receipt per request was not established by this review.
- Live-mode sessions currently require an operator token and wallet. Provider registration requires a payout address but does not prove ownership.
- A prior design (`2026-12-13-open-inference-marketplace-design.md`) is a draft; proposed verification and anchoring in that document must not be represented as already implemented.

## Approaches

1. **Free marketplace first (selected):** build truthful discovery, free routing, provider onboarding and inspectable evidence first. Defer paid funding and payouts. This matches the current free-only requirement and avoids presenting unfinished settlement as live.
2. **Paid marketplace now:** design and launch funding, settlement and payouts alongside discovery. This would demonstrate payments sooner but adds financial, security and legal decisions before free marketplace behavior is established.

## Buyer experience

- Browse and compare listings by model, provider, free price, availability and observed reliability. Show sample count and time window for measured statistics; show unknown or insufficient data instead of invented values. Distinguish configured or key-ready from actual upstream availability.
- Show the source and limitations of provider claims and checks. Display claimed privacy separately from observed evidence. A canary is a tripwire, not proof of zero retention.
- Let users select a free model and send a request through the gateway. Surface the actual selected provider, model, outcome and charge when available. Explain upstream rate limits without treating them as authentication failures.
- Do not require a connected wallet merely to browse or use free inference. Design an appropriate abuse-resistant session mechanism before replacing the current live-mode operator-token flow; do not expose operator credentials to ordinary users.
- Do not expose paid listings as free, or silently route a free request to a paid upstream model. Label listings independently verified free or provider-declared free. Independently verified listings require a trusted, sufficiently fresh price source and fail closed when price is unknown or changes. Provider-declared listings are eligible only for endpoints that use no SolRoute-held upstream key; the declaration is not independent verification. Define source freshness and refresh failure behavior during implementation planning.

## Provider experience

- Allow a provider to register and maintain its own endpoint and free model listings, identify the exact upstream model, and see listing and readiness status. Support more than one model per provider without direct database edits.
- Distinguish an independent provider listing from an operator-configured third-party pass-through such as OpenRouter. Do not imply a pass-through operator owns or operates the underlying model.
- Protect registration, listing edits and credentials with an ownership and authorization design. Validate destinations and prevent private-network access; do not expose upstream secrets to buyers. Show what is declared versus verified.
- Let providers inspect checks and their outcomes. Clearly explain what each check can and cannot establish, including limitations and a path to report or dispute incorrect results.
- A payout wallet is not required merely to list a free model. Wallet ownership proof and payout setup are prerequisites for the later paid flow, not evidence of a working payout today.

## Evidence and request records

- Provide a provider detail view with available evidence, timestamps, result type, sample size where meaningful, and links to existing audit receipts. Show missing evidence explicitly.
- Provide a request record accessible to the requester with the model, provider, time, outcome, available latency and recorded charge. Distinguish a display of gateway metadata from a signed, independently verifiable receipt; only make signature or on-chain claims when verifiable.
- Do not put prompts, responses, API keys or personal data in public records or on chain. Define access controls, retention and deletion before persisting request records.
- Solana anchoring is not required for the free release; any later anchoring must identify precisely what was anchored and must not turn an unverified claim into a verified fact.

## Our future model

The cofounder is training a model from Hugging Face for SolRoute to offer. Its model family, training method, license, hosting, availability and completion date are not yet known. Design listings so this model can be added when those facts are available, using the same declared-versus-verified distinctions and free-only pricing policy as other listings. Do not advertise it as available, trained, verified or free until confirmed. Check model and dataset licenses before offering it.

## Acceptance criteria

1. A buyer can browse and compare at least two configured listings, including a shared model offered by different providers where available, with clear unknown values and evidence links.
2. A buyer can start a free session without a wallet or operator credential, select an eligible free listing and receive a response or a clear upstream error. An unknown or non-free verified price cannot cause an upstream request; a provider-declared listing cannot use a SolRoute-held upstream key.
3. A provider can securely add, update and disable multiple free listings without manual database changes, and see their readiness and checks. Ownership and authorization are enforced on changes.
4. A user can inspect existing provider evidence and audit receipts, and access their own request record. The interface does not claim a canary proves zero retention or that metadata is a signed/on-chain receipt without verification.
5. Tests cover free-only enforcement, stale or missing pricing, listing authorization, session abuse controls, evidence visibility, provider failures and request-record access. End-to-end testing uses configured test providers without exposing secrets.
6. The future cofounder model is not shown as available until its listing details and eligibility are confirmed.

## Decisions before implementation

- Choose a trusted catalog and freshness policy for each provider, including whether independently operated providers can substantiate a zero price without an external catalog.
- Define the abuse controls and identity/session approach for wallet-free access.
- Define how independent providers authenticate and authorize inference requests without requiring buyers to share operator credentials.
- Specify the request-record retention period, access model and signing requirements.
- Decide what objective completion evidence will trigger the separate paid-marketplace specification. That later spec must address funding, provider payouts, wallet proof, reconciliation, security and legal review.
