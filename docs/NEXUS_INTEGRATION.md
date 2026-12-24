# Nexus Mods integration

## Ownership

Nexus authentication and API access belong to Ferrum Core. Game modules must not collect, store, log, or receive a user's Nexus API key. Core owns the credential store, request headers, account validation, rate-limit handling, and signed download-link resolution.

Modules request Nexus operations through a narrow, permission-checked Core service interface. A module should provide game-specific identifiers and update/install policy; it should not implement a second Nexus login flow.

## Authentication rollout

1. Development and private testing: a user may enter their own personal Nexus API key in Settings → Nexus Mods account. Core stores it in the operating-system credential manager and can validate it against the Nexus account validation endpoint.
2. Public distribution: Ferrum must complete Nexus Mods application registration. Once Nexus issues Ferrum an application slug, Core should implement the official WebSocket SSO flow and store the resulting per-user API key in the same credential store.
3. Personal API keys are a testing/personal-use bridge, not the credential strategy for a public-facing release.

## Core API client

src/nexus.rs owns the typed API client. It currently provides:
- validation of a saved or newly entered API key;
- account identity and Premium/supporter status;
- signed v3 download-link resolution for a validated game domain and numeric file-version ID;
- optional short-lived key and expires parameters for the user's website-authorised free-account download flow.

Signed CDN destinations are accepted only when they are HTTPS URLs. The client never accepts an arbitrary API base URL or arbitrary download destination from a module.

## Module boundary

The next integration stage adds the host-side module service dispatcher. Modules will request operations such as account status and file download through Core; credentials remain inside Core. Core will enforce the module's declared network and stored-credential permissions before servicing a request.

## Current limitations

- Official Nexus SSO is pending application registration and the slug from Nexus Mods.
- The UI currently supports manual personal API-key entry for development and testing.
- The shared service client exists in Core, but the module RPC bridge and Core-managed file downloader are follow-up work.
- The v3 download-link endpoint is experimental and may change; keep response parsing strict and covered by tests.