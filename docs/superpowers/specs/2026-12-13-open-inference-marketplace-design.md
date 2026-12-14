# Open inference marketplace: verification, reputation, split, anchoring

Status: draft for approval. Direction A: a verified open-weight marketplace. Fits Solana's "open marketplace for AI inference" request (choose, verify, pay; provider identity, reputation, separate verification; usage funds model developers). Solana does not verify models; the gateway does and anchors the evidence.

## 1. What makes it open
- Provider proves it controls its payout wallet by signing a registration challenge. Today only the address format is checked.
- Provider declares the exact model (open-weight repo and revision, quantization) and runs its own endpoint and credentials. The gateway must not hold provider API keys for marketplace providers; keys held for OpenRouter and OpenAI are the unverified pass-through tier.
- Listing needs no approval. New providers get a small share of traffic until evidence accumulates.
- Bond (stake) per provider is a later step against fake identities.

## 2. Verification (replaces the fixed JSON probe)
The old probe is announced, fixed and returns a string any model can print. Replace with layered evidence, each result stored with its tier and never reduced to a bare pass/fail:
1. **In-band checks.** Probes and shadow-replays of a sample of real requests travel the normal request path, so a provider cannot behave only when audited.
2. **Reference comparison.** Greedy decoding on fresh seeded prompts against our own copy of the claimed open-weight model. Compare token agreement and, when the provider exposes top-k logprobs, logprob divergence. Decide with a sequential test over many samples (not one request).
3. **Cheap consistency.** Provider-reported `prompt_tokens` against our tokenizer count for the claimed model family; response `model` field; tokens per second plausible for the claimed size.
4. **Hardware proof (opt-in, highest tier).** TEE attestation or activation hashing (TOPLOC) when a provider offers it.
5. **Signed receipt per response:** request hash, response hash, provider, claimed model, tokens, latency.

Limits to state publicly: research (Auditing Model Substitution in LLM APIs) finds software-only checks weak against subtle substitution because of inference nondeterminism; closed models cannot be verified; reference copies must be small enough to run (start with 1B to 8B models; the Oracle free ARM server fits the smallest).

## 3. Reputation
No stored number that anyone sets. The score is computed from an append-only evidence log (verification outcomes by tier, latency and error rate from real requests, uptime, volume, age, breaches). It uses a lower confidence bound so few samples score low, time decay, and a hard cap after a breach. Remove all seeded and manually updated trust values. Publish a Merkle root of the log on Solana so anyone can recompute the score.

## 4. Revenue split (built)
On settlement of a paid request, in the same database transaction:
- Provider and creator are paid from the upstream price. Creator gets 5% (`CREATOR_ROYALTY_BPS = 500`) of it only when the provider lists a creator wallet.
- The protocol keeps the routing fee (300 bps) plus rounding, and absorbs any charge capped by the reservation. The three parts always equal the charge.
- Stored in `revenue_splits`; `GET /v1/earnings/:wallet` shows accrued, unpaid amounts.
- Open issue: anyone can list their own wallet as "creator" of a model. Needs a creator registry with signed claims before royalties are paid out.

## 5. Anchoring on Solana
Use the Solana Attestation Service: one credential (SolRoute authority), schemas for `provider-check` and `canary-breach`, attestation per event with nonce = hash of the audit id, bound to the provider's wallet, closable on appeal. Start by anchoring the signed evidence hash (and later the Merkle root), not raw data. Canary is a tripwire (a fetched URL), so the attestation carries the evidence hash and an appeal path.

## 6. Payments
Not blocking. The split is accounting and works with the current prepaid credit. Customer top-ups, payment channels and payouts come later; moving customer funds needs expert legal review first.

## Order of work
1. Revenue split (done). 2. Computed reputation and evidence log. 3. In-band probes and reference comparison with one small model. 4. Signed provider registration. 5. SAS anchoring on devnet. 6. Payments and payouts.
