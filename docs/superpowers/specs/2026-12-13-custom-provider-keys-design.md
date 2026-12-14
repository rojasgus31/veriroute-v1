# Custom provider keys

Let the local SolRoute operator connect any HTTPS provider that supports OpenAI-style chat completions and bearer authentication. OpenAI is the first example. Native APIs with different request formats would require separate adapters.

## Approaches

Use the existing provider registry and route transport. Adding another OpenAI-only field would leave the same problem for the next provider. Separate adapters add no value for providers already speaking the supported protocol.

## Behavior

Keep the existing presets. Let the operator select a registered provider and set or clear its key in the local demo key editor. Show the provider's endpoint before saving. Keep the secret in server memory; never return it in status responses, forward it across redirects, or substitute another provider's key. Bind each credential to the registered provider and destination. Public registration must not confer credential-management privileges.

Use the same credential selection for chat and audits. Test with two mock providers to verify isolation, key removal, unauthenticated endpoints, and existing presets without spending API credit. Live OpenAI billing and Devnet payment testing are separate from these checks.
