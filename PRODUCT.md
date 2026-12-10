# VeriRoute

## What it is
An OpenAI-compatible API that sits in front of several AI model providers and checks them: does the provider keep prompts private, and is it serving the model it advertises? Checks are signed into shareable receipts.

## Who it is for
Developers and small teams who want to call AI models through one endpoint and know the provider is honest. Providers (GPU hosts) are the secondary audience, reached from a separate page.

## Jobs
1. Get a key and send a first request without reading docs.
2. See, in plain words, whether each provider is private and honest.
3. Run a check and share the signed receipt.

## Voice
Plain language. Say "privacy leak check", not "canary trap". Say "model authenticity", not "deterministic fingerprinting". Numbers stay exact.

## Truth constraints
- Never show a balance, usage or score the app did not receive from the gateway.
- Every button performs a real request. No fake success alerts.
- If the gateway is unreachable, say which port it should be on and offer retry.
