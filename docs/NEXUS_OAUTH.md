# Nexus Mods integration

Ferrum's Nexus integration is implemented in the core launcher so game modules can share one account and one rate-limited API client.

## OAuth desktop flow

The client uses OAuth 2.0 Authorization Code with PKCE (S256), a cryptographically random verifier and state, and a loopback callback bound to `127.0.0.1`. The authorization code is exchanged directly by Ferrum. Access and refresh tokens are stored in the operating-system credential store through the existing `keyring` dependency; they are never sent to Ferrum-operated servers.

Nexus must issue/confirm these values for Ferrum before live authentication can be tested:

- `FERRUM_NEXUS_CLIENT_ID`
- `FERRUM_NEXUS_AUTHORIZE_URL`
- `FERRUM_NEXUS_TOKEN_URL`
- `FERRUM_NEXUS_REDIRECT_URI` (must be the exact registered `http://127.0.0.1:<port>/<path>` callback)
- Optional `FERRUM_NEXUS_OAUTH_SCOPE`, exactly as supplied by Nexus.

No client secret is embedded; this is a public desktop client. Ferrum refuses non-HTTPS OAuth endpoints and non-loopback callbacks. Do not use guessed endpoints, client IDs, scopes or redirect URIs.

Commands:

- `ferrum-launcher nexus-login`
- `ferrum-launcher nexus-whoami`
- `ferrum-launcher nexus-logout`

## API client

The shared REST client sends `Application-Name: Ferrum Launcher`, the Cargo package semantic version as `Application-Version`, and a matching User-Agent. It performs explicit caller-requested GETs only; it does not crawl games/mods or mirror Nexus metadata.

The OAuth bearer-token authorization scheme for REST v1 must be confirmed by Nexus before enabling production API calls. If Nexus requires a different token exchange or authorization header, update the client to their supplied contract rather than converting or reusing a personal API key.

## Remaining registration work

This branch is a buildable protocol foundation, not proof of a live registered-client integration. Nexus must supply the client registration details and confirm the REST authorization format and permitted scopes. After that, run the PKCE login against a real test account and exercise one low-volume metadata request and one user-initiated file-download-link request. Do not distribute a public release until Nexus has reviewed the test build and issued Ferrum's application registration.
