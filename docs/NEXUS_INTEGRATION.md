# Nexus Mods integration

## Ownership

Nexus authentication and API access belong to Ferrum Core. Game modules must not collect, store, log, or receive a user's Nexus API key. Core owns the credential store, request headers, account validation, signed download-link resolution, CDN transfer, and private archive staging.

Modules request Nexus operations through the Core-hosted UI action service. The module supplies game/file identifiers and game-specific update policy; Core supplies the authenticated Nexus operation. The API key never crosses the module process boundary.

## Authentication rollout

1. Development and private testing: a user may enter their own personal Nexus API key in Settings → Nexus Mods account. Core stores it in the operating-system credential manager and validates it against the Nexus account validation endpoint.
2. Public distribution: Ferrum must complete Nexus Mods application registration. Once Nexus issues Ferrum an application slug, Core should add the official WebSocket SSO flow and store the resulting per-user API key in the same credential store.
3. Personal API keys are a testing/personal-use bridge, not the credential strategy for a public-facing release.

## Core API client

src/nexus.rs owns the typed API client. It provides:
- validation of a saved API key;
- account identity and Premium/supporter status;
- internal signed v3 download-link resolution for a validated game domain and numeric file-version ID;
- streamed archive downloads into Core-owned private staging, with per-file progress, optional catalogue-size verification, and SHA-256 calculation;
- parsing of website-issued NXM links for free-account downloads; Core verifies the NXM game domain and exact file ID before using the temporary key/expiry pair.

Signed CDN destinations are accepted only when they are HTTPS URLs. The client never accepts an arbitrary API base URL or arbitrary download destination from a module.

## Module service interface

Modules invoke these methods as declarative UI actions:
- core.nexus.account.status — returns whether a Nexus credential is connected;
- core.nexus.account.validate — validates the saved credential and returns account details;
- core.nexus.file.download — resolves the signed CDN destination internally, streams the archive into Core-owned staging, and returns only the staged path, byte count, and SHA-256 digest.

Core verifies that the calling module is enabled, compatible with the installed Core version, and has explicitly declared and received approval for both NetworkAccess and UseStoredCredentials. Unknown Core Nexus methods fail closed. The module never receives the saved API key or signed CDN URL. The download service validates HTTPS destinations, refuses symlinked staging paths, enforces an 8 GiB transfer limit, and verifies catalogue size when supplied.

## Current limitations

- Official Nexus SSO is pending application registration and the slug from Nexus Mods.
- The UI currently supports manual personal API-key entry for development and testing.
- Free-account downloads require the user to paste the complete NXM link generated for that exact file by Nexus' Download with Manager action. Core validates the game and file identity and does not forward the link to the module.
- Batch download orchestration is not yet available; modules currently request one file per action.
- The v3 download-link endpoint is experimental and may change; keep response parsing strict and covered by tests.

## Streaming download implementation

Core enables Reqwest's `stream` feature for archive transfers. The lockfile records
its `futures-util`, `tokio-util`, and target-specific `wasm-streams` dependencies.
The downloader writes bounded chunks to a private temporary file, reports byte
progress, computes SHA-256 while receiving data, and removes the temporary file
when a transfer, flush, or final rename fails.
