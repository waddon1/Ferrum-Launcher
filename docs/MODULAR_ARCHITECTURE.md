# Ferrum Modular Architecture

## Status (reviewed 2026-12-21)

This document began as a design plan for the `modular-architecture` branch. The
modular host has since been implemented on the active `Linux-Vulkan` Core branch,
and the Minecraft module is developed separately on `module-repository`.

Implemented in Core include the module manifest/catalogue and package lifecycle,
the JSON-lines process protocol, generic module discovery and UI contributions,
module-scoped navigation, persistent activation state, version-scoped permission
approval, and host-side per-method permission enforcement. The Minecraft module is
a separate Cargo package with its own manifest and executable; it is not compiled
into Core as a feature-gated binary.

The migration is not complete. Core still contains legacy Minecraft-specific GUI,
CLI, event, settings and service code, and the first-party Minecraft adapter/DTO
boundary has not been fully removed. The module's feature surface is also still
experimental and must not be described as complete launcher parity. The detailed
source ownership list and remaining blockers are in
[CORE_EXTRACTION_TRACKER.md](CORE_EXTRACTION_TRACKER.md).

Current release/development branches:
- `Linux-Vulkan`: Ferrum Core Linux Vulkan application and release builds.
- `module-repository`: Minecraft module and FME development, tests and package builds.
- Windows porting is paused until the Linux AppImage and Flatpak release paths are stable.

The current Core version is recorded in the root `Cargo.toml`; the Minecraft
module version is recorded in `modules/minecraft/Cargo.toml` and
`modules/minecraft/module.json`.

## Goals

- Make Ferrum Core useful with zero game modules installed.
- Move game-specific workflows into independently installable modules.
- Keep the existing Minecraft launcher working throughout the migration.
- Allow modules to be implemented in Rust or another language.
- Support Linux (including Bazzite) and Windows without coupling the protocol to a
  particular graphics backend or operating system.
- Make module installation, updates, permissions, and compatibility explicit.

## Non-goals for the first milestone

- Rewriting the existing Minecraft features.
- Loading arbitrary Rust dynamic libraries into the Ferrum process.
- Running third-party modules silently or granting unrestricted filesystem access.
- Implementing the Mass Effect module before the module contract is stable.

## Proposed component model

### Ferrum Core

Ferrum Core is a game-neutral application shell and module platform. It is not a
Minecraft launcher with optional plugins. It must remain useful with zero game
modules installed and must not contain game-specific workflows.

Core owns only shared platform capabilities:

- Application window, navigation host, themes, accessibility and global UI preferences.
- Module catalogue, discovery, installation, update, enable/disable and removal.
- Module process lifecycle, protocol negotiation and version compatibility.
- Host-enforced permissions, user consent and secure credential storage.
- Shared file-picker, download/cache, logging, diagnostics and progress primitives.
- Shared provider integrations that are genuinely reusable across games. Nexus Mods is a planned Core-owned service: account connection/SSO and secure credential lifecycle, API communication, mod search/browse, metadata and file discovery, download-link handling, download transport, caching, rate limits and provider error reporting. This is shared infrastructure, not game-specific mod installation logic.
- A stable, game-neutral module UI contribution and RPC host.

Core must not own game tabs, game data models, game-specific settings,
game launchers, game-specific mod managers, modpack formats, game-specific network
clients or game-specific CLI commands. A shared provider service such as Nexus is
permitted in Core only when its responsibilities remain game-neutral and are reused
through a declared module contract; Core must not decide how a particular game's
mods are installed. Shared services must remain genuinely game-neutral;
a convenience wrapper around game-specific logic does not make that logic a Core
responsibility.

### Shared mod-provider services

Cross-game provider integrations belong in Ferrum Core when multiple modules need
the same account, search, metadata or download infrastructure. Nexus Mods is the
first planned example because games such as Mass Effect Legendary Edition and
Fallout: New Vegas can reuse one authenticated connection and provider client.

The Core Nexus service should own the provider-facing concerns: user-authorised
account connection/SSO, secure credential storage through host facilities, API
requests, search and browse, mod metadata, file listings, download-link requests,
download transport, caching, rate-limit handling and provider errors. It must not
own game-specific compatibility decisions, dependency resolution, archive layout
interpretation, destination paths or installation/removal operations.

Modules declare their provider capabilities and game identifiers, then request
provider operations through a versioned, permission-checked Core service contract.
Each module remains responsible for deciding whether a result is compatible and
how its files are installed. FME may provide provider-neutral archive inspection,
staging and mod-management primitives, but must not duplicate the Nexus API client
or account integration inside each game module.

Manual browser downloads and local archive imports remain supported independently
of provider authentication and public API approval. Nexus functionality can be
introduced incrementally: authorised metadata/search access first, followed by
file discovery and direct downloads when the public Ferrum application is approved.

### Game modules

A game module owns the complete experience for its game: its screens and navigation
contributions, data models, authentication, installation and launch lifecycle,
modding workflows, game-specific network clients, settings, caches and migrations.
The module may use any implementation language supported by the versioned protocol.
It communicates with the host only through documented, permission-checked contracts.

Minecraft is the first module and must absorb every existing Minecraft capability,
not just Modpack Studio. Mass Effect Legendary Edition Multiplayer (LMP) is planned
as a separate module, followed by other game-modding modules. Installing or removing
one module must not add or remove unrelated game functionality from Core. See
MINECRAFT_MODULE_MIGRATION.md for the full extraction inventory and acceptance gates.

Modules are independently versioned executables, not Rust `.so`/DLL plugins. This
avoids Rust ABI instability and lets modules use their own dependency graph and
implementation language.

## Module process protocol

The initial transport should be JSON messages over standard input/output:

- One JSON object per line.
- Requests and responses carry protocol version, request ID, method, and structured
  parameters/results.
- Standard output is reserved for protocol messages; diagnostics go to standard
  error.
- The host handles process lifetime, cancellation, timeouts, and crash reporting. Incoming protocol lines are capped at 1 MiB so a module cannot force unbounded host memory growth by emitting an oversized or unterminated message.
- Unknown protocol versions and unsupported required capabilities fail closed.
- The protocol must define an initialization/handshake exchange before commands run.

The protocol should be specified independently of the GUI so it can be tested with
headless module processes. Avoid exposing internal Rust types as the public contract.

## Manifest and catalogue

Each installed module has a manifest containing at least:

- Stable reverse-domain module ID and display name.
- Module version and protocol compatibility range.
- Supported operating systems and CPU architectures.
- Executable entry point and package file inventory.
- SHA-256 hashes for downloaded package artifacts.
- Declared capabilities/permissions and a human-readable reason for each.
- Optional game identifiers and detection hints.

The catalogue index should be versioned and signed by the project maintainers.
Package hashes provide integrity checking; signatures establish publisher
authenticity. Do not treat a hash alone as proof of publisher identity.

Installation requires explicit user action and a clear permission summary. Updates
must be verified before activation, and the previous module version should be
retained until the new version passes its startup/handshake check.

## Permission model

Capabilities should be narrow and declared, for example:

- Read game installation metadata.
- Read or write within a selected game directory.
- Read or write within a Ferrum-managed data directory.
- Download files from declared network services.
- Launch a game process.

The host should request consent when a module needs a capability that has not already
been granted.

Core's current Linux Vulkan branch has automated AppImage, Flatpak and dependency-audit workflows. The Minecraft module has its own Linux x86_64 CI workflow on `module-repository`. The older `modular-architecture` cross-platform workflow is a historical development check, not the active release pipeline. Do not infer current release readiness from its historical run records; inspect the active branch workflows and their latest results. A module is native executable code, so the permission model is a host
policy and transparency boundary, not a perfect operating-system sandbox. Strong
isolation would require platform-specific sandboxing and is a separate design task.

## Storage layout

Use platform-native application data locations. On Linux, the intended default is
under `$XDG_DATA_HOME/ferrum-launcher/` (falling back to
`~/.local/share/ferrum-launcher/`), with modules stored in a versioned structure
such as:

```text
modules/
  <module-id>/
    <version>/
      manifest.json
      module executable and assets
```

Configuration, cache, and state should use their corresponding XDG locations.
Windows should use the user's local application data directory. Existing Minecraft
data must not be moved or deleted as part of the initial architecture work; migration
requires an explicit, tested compatibility plan.

## Migration plan

1. **Baseline and boundaries** — map the current application modules, persistent
   data paths, background tasks, GUI state, and build/packaging assumptions.
2. **Core contracts** — add protocol and manifest types with unit tests. Keep them
   independent from Minecraft implementation details.
3. **Module host prototype** — launch a module executable, negotiate protocol
   compatibility, exchange requests, and handle errors/timeouts. The first host
   implementation now performs the handshake and serial request/response exchange;
   an executable fixture and integration tests are still required.
4. **Core shell integration** — add module discovery and an empty-state experience;
   do not remove or relocate Minecraft code yet.
5. **Minecraft extraction** — move game-specific services incrementally behind the
   module contract while preserving existing data and behaviour.
6. **Catalogue and lifecycle** — add signed index verification, installation,
   updates, rollback, disable, and uninstall.
7. **Mass Effect module** — integrate the native Rust LMP manager after the module
   contract is stable and tested.
8. **Third-party SDK** — publish protocol documentation, example module, and
   packaging/validation tooling.

## Branch and release policy

The design work in this document is now implemented on separate active branches;
do not follow the original `modular-architecture` branch instruction above.
Keep Core and Minecraft module versioning/builds independent:

- Core changes and Linux Vulkan release builds belong on `Linux-Vulkan`.
- Minecraft module and FME changes/builds belong on `module-repository`.
- Core CI must not build the Minecraft module as part of the Core package.
- Module CI must build the standalone module package and its binaries independently.
- Do not resume Windows release work until Linux AppImage and Flatpak builds are stable.

The module-free Core startup, real module installation/upgrade/rollback lifecycle,
and full end-to-end Minecraft workflows remain validation requirements. A green
compile/test workflow is not a substitute for testing those user journeys.


## Initial repository assessment

The current application is still a transitional monolith: its GUI, CLI, services
and Minecraft domain types are compiled into one executable. The target is a small,
game-neutral Ferrum host plus separately installed game-module executables. The
migration must physically move game-specific code and data ownership out of Core;
adding an RPC façade while retaining game logic in the host does not satisfy the
architecture.

### Current boundary observations

- `src/main.rs` declares nearly all application modules and owns a Minecraft-specific
  CLI. The command model and help text will need to become host/module aware over time.
- `src/gui/mod.rs` owns the full `eframe` application shell, but its `App` state and
  tab navigation are strongly Minecraft-specific. Avoid trying to extract the entire
  GUI in one step.
- `src/events.rs` is a global event bus whose event enum contains Minecraft types
  such as Modrinth hits, Packwiz updates, Minecraft capes, and instance choices.
  A future host protocol must not reuse this enum as its public module API.
- `src/util.rs` combines reusable HTTP/download helpers with application data paths
  and download-control state. These are candidates for separation into core services,
  after their current callers and data behaviour are covered by tests.
- `src/settings.rs` currently mixes global UI preferences with Minecraft launch
  defaults. These settings should be split into host preferences and module-owned
  settings without silently changing existing JSON compatibility.
- `src/instance.rs`, `src/auth.rs`, `src/java.rs`, `src/launch.rs`,
  `src/loaders.rs`, `src/mojang.rs`, `src/modrinth.rs`, `src/mods.rs`,
  `src/packwiz.rs`, `src/skin.rs`, and Minecraft-specific backup/sandbox code
  form the likely Minecraft module domain. Their dependencies need to be untangled
  before moving them.
- `src/storage.rs` is a small reusable filesystem-copy abstraction and is a likely
  core utility, subject to tests on both operating systems.
- `src/updater.rs` updates the launcher executable and therefore belongs to the
  host/core, not a game module.

### Existing data compatibility

The current data root is selected by `WADDON1_LAUNCHER_DIR` (or the older
`RUSTLAUNCH_DIR` override). On Linux it defaults to
`$XDG_DATA_HOME/waddon1-launcher` (or `~/.local/share/waddon1-launcher`), with
legacy migration from `rustlaunch`. On Windows it currently defaults to
`%LOCALAPPDATA%/Waddon1Launcher`.

This layout is already used for settings, account credentials metadata, shared
Minecraft libraries/assets/versions, runtimes, and instances. Do not rename or move
these paths during the first modularisation milestone. A future migration can add
new Ferrum-named directories while retaining compatibility and explicit migration.

### Recommended extraction order

1. Keep the host protocol, module manager, permissions and UI renderer game-neutral.
2. Move all Minecraft domain code, settings, credentials, events, CLI commands and
   filesystem ownership into the Minecraft module behind versioned RPC.
3. Make the Minecraft module provide its complete UI, including every existing launcher,
   account, instance, mod, Packwiz and Modpack Studio workflow.
4. Move all other game-specific code out of Core; shared code may remain only when it
   has no game-specific concepts or dependencies.
5. Prove feature parity and data migration, then delete the old in-process Minecraft
   implementations, GUI state, event variants and CLI commands.
6. Test that Core starts, builds and operates with no game modules installed, and that
   installing/removing one module does not affect another.

This order avoids making a large GUI rewrite and keeps the current application
usable while the architecture changes.

## Current module management UI milestone

The graphical host now includes a **Modules** page. It reads the local versioned
module inventory from the existing Ferrum data root, shows each validated module's
identity, version, description, and declared permissions, and reports installations
that failed discovery. A user can request removal of one exact installed version;
the page requires an explicit confirmation and leaves other versions untouched.

The Modules page browses the remote catalogue, reviews release metadata, and records
user-selected permissions for an exact module ID and version. Previously approved
permissions are preselected; unchecking and saving revokes those approvals. Missing
or invalid permission stores fail closed. Release review explicitly warns that
publisher signatures are not yet verified. Package installation and module launch
remain disabled, and saved consent is enforced by the host RPC dispatch layer for the registered Minecraft methods; filesystem roots and OS-level process isolation are still not enforced.

### Catalogue browser

The Modules page fetches and validates the official catalogue from the temporary
module-repository branch. It displays module descriptions, available non-yanked
versions, and optional homepage/source links. The catalogue is currently empty;
this is intentional until the first real module package and release metadata are
ready. The UI does not fabricate sample modules or imply that installation is
available yet.


## Minecraft RPC contract milestone

The first application-level API is defined in `docs/MINECRAFT_MODULE_API.md` and
implemented as transport DTOs and stable method identifiers in
`src/module_system/minecraft.rs`. It covers module description, instance listing,
modpack search/install, update checks, instance update/launch/removal, and account
status. The DTOs deliberately omit absolute paths and credential material. Unit
tests cover stable method names and representative JSON round trips. The first
read-only operation, `minecraft.instances.list`, is now implemented by the separate
`ferrum-minecraft-module` process. It reads the existing instance metadata format
and returns path-free summaries. Search, installation, updates, launch, removal,
and account status remain contract-only; the legacy launcher still owns those
services and the GUI/CLI have not yet switched to module RPC.

The cross-platform workflow checks formatting and runs the module-host integration
test on Ubuntu 24.04 and Windows 2022. The first run against the formatted
first-party module is in progress; results will be recorded after both jobs finish.


## Source-level extraction tracker

See [CORE_EXTRACTION_TRACKER.md](CORE_EXTRACTION_TRACKER.md) for the file-by-file ownership map, confirmed remaining violations, and completion gates. This tracker is authoritative for physical extraction: RPC wrappers alone do not count as migration.
