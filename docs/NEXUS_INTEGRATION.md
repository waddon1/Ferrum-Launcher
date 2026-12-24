# Nexus Mods integration

## Ownership

Nexus authentication and API access belong to Ferrum Core. Game modules must not collect, store, log, or receive a user's Nexus API key. Core owns the credential store, request headers, account validation, and signed download-link resolution.

Modules request Nexus operations through the Core-hosted UI action service. The module supplies game/file identifiers and game-specific update policy; Core supplies the authenticated Nexus operation. The API key never crosses the module process boundary.

## Authentication rollout

1. Development and private testing: a user may enter their own personal Nexus API key in Settings → Nexus Mods account. Core stores it in the operating-system credential manager and validates it against the Nexus account validation endpoint.
2. Public distribution: Ferrum must complete Nexus Mods application registration. Once Nexus issues Ferrum an application slug, Core should add the official WebSocket SSO flow and store the resulting per-user API key in the same credential store.
3. Personal API keys are a testing/personal-use bridge, not the credential strategy for a public-facing release.

## Core API client

src/nexus.rs owns the typed API client. It provides:
- validation of a saved API key;
- account identity and Premium/supporter status;
- signed v3 download-link resolution for a validated game domain and numeric file-version ID;
- optional short-lived key and expires parameters for the user's website-authorised free-account download flow.

Signed CDN destinations are accepted only when they are HTTPS URLs. The client never accepts an arbitrary API base URL or arbitrary download destination from a module.

## Module service interface

Modules invoke these methods as declarative UI actions:
- core.nexus.account.status — returns whether a Nexus credential is connected;
- core.nexus.account.validate — validates the saved credential and returns account details;
- core.nexus.file.download_links — resolves signed CDN links for a game domain and file-version ID, optionally with a current NXM key/expiry pair.

Core verifies that the calling module is enabled, compatible with the installed Core version, and has explicitly declared and received approval for both NetworkAccess and UseStoredCredentials. Unknown Core Nexus methods fail closed. The module receives only the response data, never the saved API key.

## Current limitations

- Official Nexus SSO is pending application registration and the slug from Nexus Mods.
- The UI currently supports manual personal API-key entry for development and testing.
- The service bridge currently resolves signed links; Core-managed streaming downloads and progress reporting are the next stage.
- The v3 download-link endpoint is experimental and may change; keep response parsing strict and covered by tests.