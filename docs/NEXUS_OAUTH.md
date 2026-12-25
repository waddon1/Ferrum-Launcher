# Nexus Mods integration

Ferrum's Nexus integration lives in the core launcher so game modules can share one authenticated API client. Nexus has two separate stages for public application approval; they must not be conflated.

## Stage 1: application-review build

Nexus's published acceptable-use guidance asks developers to provide a test build using a personal API key before app registration. Ferrum therefore provides the opt-in Cargo feature nexus-testing-personal-api-key.

Build the review binary:

~~~sh
cargo build --locked --release --features nexus-testing-personal-api-key
~~~

Enter the personal key without echoing it or putting it in shell history:

~~~sh
read -r -s -p "Nexus Mods personal API key: " FERRUM_NEXUS_TEST_API_KEY
printf '\n'
export FERRUM_NEXUS_TEST_API_KEY
./target/release/ferrum-launcher nexus-set-api-key
unset FERRUM_NEXUS_TEST_API_KEY
~~~

Ferrum makes one explicit validation request to GET https://api.nexusmods.com/v1/users/validate using the APIKEY header. It stores the key in the operating-system credential store only after validation succeeds. The value is never printed, included in process arguments, written to Ferrum settings files, or sent to a Ferrum-operated server.

The personal-key command and personal-key request path are compiled only when the review feature is enabled. Do not enable this feature in normal release builds. nexus-logout removes both the saved OAuth token record and any review key.

## Stage 2: registered application authentication

After the test build is reviewed, Nexus can provide Ferrum's application registration details. Nexus's published API client documentation describes application SSO using the registered application slug. That is the intended post-registration route to implement for the public release: user consent in the browser, a short-lived SSO session, a user API key returned through the SSO channel, then local OS-credential-store storage. The SSO slug is not the same thing as an OAuth client ID.

The current Rust OAuth implementation is a separate configurable protocol path based on Nexus's public OAuth demo and API client support. It uses Authorization Code + PKCE S256, an unpredictable verifier and state, a browser redirect, direct code exchange, secure local storage, access-token expiry handling and refresh-token rotation. OAuth is not assumed to replace the registered SSO workflow: keep it disabled until Nexus confirms Ferrum's OAuth client registration, production endpoints, redirect URI, scopes and intended support status.

OAuth configuration, supplied only from values confirmed by Nexus:

- FERRUM_NEXUS_CLIENT_ID
- FERRUM_NEXUS_AUTHORIZE_URL
- FERRUM_NEXUS_TOKEN_URL
- FERRUM_NEXUS_REDIRECT_URI (the exact registered http://127.0.0.1:<port>/<path> loopback URI)
- Optional FERRUM_NEXUS_OAUTH_SCOPE

Only the official Nexus user-service hosts users.nexusmods.com and users.nexusmods.dev are accepted; authorization/token endpoints must be HTTPS and use the expected OAuth paths. The authorize and token endpoints must share the same host. Do not ship the public demo's public_test client ID or development endpoint as production configuration.

## REST API behaviour

Authenticated requests identify Ferrum consistently with:

- Application-Name: Ferrum Launcher
- Application-Version: <Cargo package version>
- User-Agent: FerrumLauncher/<Cargo package version>

The shared client uses a persistent HTTP client, a 30-second timeout, disables redirects so credentials cannot be forwarded to another origin, restricts REST URLs to https://api.nexusmods.com/v1/, caps JSON responses at 8 MiB and spaces requests at no more than 20 per second. It does not retry HTTP 429 responses; it surfaces Retry-After when provided so callers can back off instead of bypassing Nexus quotas.

Ferrum must only request data needed for a user-facing action. No bulk crawling, mirroring or rehosting Nexus catalogues, and no background request loop using a user's key. User-initiated file-link requests must remain tied to the user's selected mod and download action.

## Commands

- ferrum-launcher nexus-login: OAuth PKCE login, once Nexus has supplied and confirmed the production configuration.
- ferrum-launcher nexus-whoami: validate the stored review key or query OAuth user information.
- ferrum-launcher nexus-logout: remove local Nexus credentials.
- ferrum-launcher nexus-set-api-key: available only in the review build.

## Remaining work before public release

1. Obtain Nexus's app slug and complete the registered SSO flow (or obtain written confirmation that OAuth is the required production mechanism).
2. Confirm the exact API headers, OAuth token lifecycle and permitted scopes with Nexus.
3. Add account connection/status to Ferrum's graphical settings UI and route module requests through the shared client.
4. Add typed, user-initiated mod metadata and download-link methods; modules must not make unrestricted generic API requests.
5. Send Nexus the review build, source code, application name, description and logo, then wait for their approval before publishing the registered integration.

The review feature is not the production authentication mode, and the current CLI-only integration is not yet an end-to-end GUI implementation.
