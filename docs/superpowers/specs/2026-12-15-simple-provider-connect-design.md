# Simple provider connect: key in, models out

Status: approved by the user in conversation ("correct apply the changes").

## Intent
Adding a provider today asks for seven fields (name, base URL, SunRoute model name, the provider's model ID, payout wallet, price, then a key). The user wants two steps: paste an API key, tick the available models. No base URL, no model-name mapping, no price.

## Goals
- Pick a provider from a server-side list, paste a key, press "Find models", tick models, "Add".
- The browser never sends a URL. The gateway holds the base URL per provider.
- The key is saved encrypted (existing vault) and the models route immediately.
- Free models are listed first.

## Non-goals / anti-goals
- No custom endpoint in this screen. The Marketplace tab's "list an endpoint you operate" keeps its URL field; it is a different audience.
- No paid pricing UI. Price defaults to free (0).
- A key must not be stored if the provider rejects it, and must never be logged or echoed.

## Constraints
- Reuse the existing seeded providers (OpenRouter, Groq, Gemini): connecting one of them adds models to that existing row, so no duplicate rows.
- Payout wallet comes from the connected wallet when there is one, otherwise a gateway default; it is never typed in this flow.
- Operator-token and existing registration rules still apply to anything that mutates providers.

## Approaches considered
1. **Server-side provider list + discover/connect endpoints (chosen).** Browser sends `{provider, api_key}`; gateway fetches `GET {base}/models` and registers. Smallest trust surface (no user URLs), key never leaves the gateway after entry.
2. Browser calls the provider directly to list models. Rejected: CORS fails for most providers and the key would be exposed to page scripts.
3. Keep the form, hide fields behind defaults. Rejected: still needs a base URL and a model ID the user cannot know.

## Design
- Providers list (id, display name, base URL, auth style, free-model rule): OpenRouter, Groq, Google Gemini, OpenAI.
- `POST /v1/providers/discover {provider, api_key}` -> `{models: [{id, name, free, price_micros_per_million}]}`. Does not persist the key.
- `POST /v1/providers/connect {provider, api_key, models: [id...]}` -> registers/extends the provider, stores the key via `set_provider_key`, returns the provider.
- Studio Add tab: provider cards -> key -> Find models -> checklist -> Add.
