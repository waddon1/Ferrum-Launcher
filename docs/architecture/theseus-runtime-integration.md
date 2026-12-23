# Theseus runtime integration

## Decision

Use Modrinth Theseus as Ferrum's Minecraft modpack runtime for installation, installed-pack library operations, mod content management, modpack updates, and launching. Keep Ferrum Modpack Studio as the authoring environment. Keep FME for individual-mod provider integrations (Nexus Mods and supported CurseForge workflows) and Studio workflows; do not use FME to install or manage Minecraft modpacks.

Pin the upstream source to an exact commit rather than tracking `main`. The initial audit used Modrinth `modrinth/code` commit `40db6f53103793ff08b8b725e09094a7091bba91`; re-audit and select a tested pin before implementation.

## Upstream application-behaviour isolation (shipping blocker)

Ferrum's policy is stricter than the upstream defaults: **no telemetry and no Discord integration**. These are disabled in the runtime build, not merely offered as user preferences.

The pinned upstream revision defaults both `telemetry` and `discord_rpc` to enabled. The runtime therefore builds from a reproducibly patched checkout using `prepare-upstream.sh` and the patch under `patches/`. The preparation step applies the privacy patch and then runs `remove-telemetry.py` against the exact pinned source. This removes the analytics SDK dependency, analytics client/state module, public analytics event/reset/drain API, installation-ID management code, account sign-out events, Minecraft authentication telemetry helpers, instance-created/instance-start events, and the server-play/playtime reporting requests. It also removes stale SQLx query metadata for the deleted analytics-ID queries.

The database compatibility columns are retained so existing Theseus databases still migrate safely, but Ferrum forces `telemetry`, `discord_rpc`, and `personalized_ads` to false after legacy migration and on every settings write. Any existing analytics installation-ID row is deleted. Local playtime accounting remains enabled and is never submitted to Modrinth.

The same preparation step removes the Discord Rich Presence crate, IPC implementation, state module, and state field from the compiled app-lib source. Social friend APIs, friend status state/events, notification forwarding, and the automatic presence reconnect loop are also removed. The underlying WebSocket and TCP bridge are retained as a dedicated `TunnelTransport` implementation. It is not opened during startup, login, account switching, or credential refresh; the explicit `api::tunnel::open_port` entry point establishes the authenticated connection only when a tunnel is requested. Account changes and sign-out close any existing tunnel connection without reconnecting. The old friends state module and social API are removed from app-lib. Modrinth credential refresh remains enabled where required for normal account/API functionality. CI checks fail closed if telemetry, Discord IPC, social presence APIs, or automatic tunnel startup are reintroduced.

These restrictions are unconditional in the Ferrum build. There is no telemetry or Discord toggle in the initial release. Any future reconsideration requires a separate explicit product decision and privacy review; it must never silently enable either integration. Standard API requests required to search/download Modrinth content are not telemetry.

Keep the Ferrum user-agent accurate where the upstream API permits it, retain API-required identification, and remove Modrinth App branding. Never imply Ferrum is an official Modrinth product.

## Runtime boundary

The Minecraft module is invoked as a short-lived process for each RPC request. Its UI cache comments explicitly document that lifecycle. Therefore, Theseus must not be initialised inside an ordinary module request: its global `State` is a process-wide singleton, and it owns a SQLite database, content-store process lock, filesystem watcher, process manager, recovery tasks, and background workers.

Run Theseus in a dedicated, persistent `ferrum-theseus-runtime` process. The Minecraft module remains the host-facing RPC adapter and communicates with the runtime over a local Unix-domain socket. Runtime state lives under `<data-root>/runtime/modules/io.github.waddon1.minecraft/theseus-runtime`, outside Core's versioned module installation tree. The module migrates the earlier `modules/<module-id>/theseus-runtime` directory into this location on first UI registration, preserving existing data. The runtime owns all Theseus state and is started on demand by the module adapter (with a single-instance lock and stale-socket recovery). It must not share its SQLite database or content-store directories with FME.

Initial runtime requirements:

- Initialise `theseus::EventState::init()` before `theseus::State::init()` (non-Tauri build).
- Use a Ferrum-specific app identifier and a dedicated data/config directory below the Minecraft module's private data root.
- Keep the runtime socket and its parent directory private to the current user (directory mode 0700, socket mode 0600); reject symlinks and unsafe paths.
- Use a versioned, bounded JSON-lines request/response protocol. Never expose arbitrary filesystem paths or raw Theseus internals to the UI.
- Keep the runtime alive across individual module RPC invocations. Handle concurrent requests safely and serialise operations that mutate the same instance.
- Shut down after 60 seconds idle only when there are no connected requests, active install jobs, or running Minecraft processes; keep the runtime alive while a game or installation is active.
- Persist installation jobs and expose job snapshots, cancellation, pause/resume, retry and recovery through Ferrum's own RPC adapter.
- Do not make Tauri a dependency of Ferrum. Progress and job state should be forwarded through the Ferrum module protocol.

A linked Theseus dependency in the existing module binary is not the selected design: it would inherit the per-request process lifecycle and combine the GPL-3.0-only Theseus backend with the existing module binary. The sidecar boundary keeps the runtime independently buildable and allows licensing/distribution to be reviewed explicitly. This is an architectural boundary, not a guarantee of a particular legal outcome; review GPL obligations before distribution.

## Initial API mapping

Use the public Theseus APIs rather than reimplementing their workflows:

| Ferrum operation | Theseus API |
| --- | --- |
| Installed pack library | `theseus::instance::list` |
| Inspect a Modrinth pack version | `theseus::pack::install_from::get_instance_from_pack` |
| Install a Modrinth pack | `theseus::install::create_modpack_instance` |
| Import an MRPack | `theseus::install::create_modpack_instance` with `CreatePackLocation::FromFile` |
| Install/update pack on existing instance | `theseus::install::install_pack_to_existing_instance` |
| Install job lifecycle | `theseus::install::{list_jobs,get_job,pause_job,resume_job,cancel_job,retry_job}` |
| Instance content inventory | `theseus::instance::get_content_items` |
| Launch/stop | `theseus::instance::{run,kill}` |
| Instance metadata and settings | `theseus::instance::{get,edit}` |

Check public signatures and serialisation types against the pinned revision during implementation. Some app-facing Modrinth functionality is glue in `apps/app`, not part of the public Theseus library; do not assume those wrappers are callable from Ferrum.

## Modpack update policy

- Detect and display pack-level updates automatically.
- Never apply an update automatically.
- Before applying, build a Ferrum-owned preview showing the old and proposed pack versions, Minecraft/loader changes, added/removed/updated mods, and any relevant override/config changes.
- Require explicit user approval, then invoke Theseus' existing-instance pack installation/update job.
- Preserve worlds, configs, user data, pinned versions and lockfiles wherever the upstream workflow permits; report any destructive or unsupported change before approval.
- Do not automatically poll individual mod updates. Individual mod checks remain user-initiated, or are included in a user-approved modpack update.

## Storage and migration

- Use a dedicated Theseus data root initially; do not point Theseus at the existing FME instance directory or reuse FME metadata.
- Do not silently move, rewrite, or delete existing FME-managed instances.
- Existing instances should be imported through a deliberate, validated migration path after client installation and launch have been proven.
- Keep Modpack Studio project files and FME manifests separate from Theseus-managed installed instances.

## Delivery sequence

1. Build the standalone runtime against a pinned Theseus revision and validate state initialisation, private IPC, clean shutdown/restart, account flow, process supervision and job recovery.
2. Prove a real Modrinth modpack can be installed and listed using the Theseus APIs.
3. Prove launch and gameplay with a real authenticated Minecraft account.
4. Wire the Ferrum module adapter to the runtime and replace only Modrinth modpack install/library/launch paths.
5. Add mod content management, pack update detection, preview and approval.
6. Rework the Library UI to match Featured's card layout while showing installed packs only.
7. Evaluate server installation separately; the audited Theseus APIs establish client pack workflows, not a complete dedicated-server provisioning API.

## Licensing and branding

The upstream `packages/app-lib/COPYING.md` states that the Modrinth App backend is GPL-3.0-only and prohibits reuse of Modrinth branding without written permission. Preserve required license/copyright notices and source availability for any distributed GPL-covered runtime. Remove Modrinth branding assets and do not imply Ferrum is an official Modrinth product. Obtain appropriate legal review of the final packaging and process boundary before shipping.
