# Custom provider keys implementation plan

**Goal:** one local operator key editor for registered compatible providers.
**Spec:** `docs/superpowers/specs/2026-12-13-custom-provider-keys-design.md`

- Test credential isolation, endpoint changes, removal and unauthenticated requests.
- In `proxy.rs`, scope secrets by provider ID and exact endpoint, keep preset environment keys, disable redirects, protect updates with an operator token and expose endpoint metadata without secrets.
- Update the Rust and Next.js Studio editors with destination selection, save and clear actions.
- Run workspace tests and frontend typechecking. Document local setup and verify the rebuilt gateway.
