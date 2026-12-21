# Core-to-module extraction tracker

This document tracks source ownership, not just feature parity. A feature is not
considered migrated while its implementation, state, event types, settings, or
game-specific dependencies remain compiled into Ferrum Core.

## Target workspace boundary

- **Ferrum Core**: application shell, module catalogue and lifecycle, generic
  protocol, permission consent/enforcement, generic UI renderer, platform services.
- **Minecraft module**: all Minecraft launcher, account, instance, Java/runtime,
  loader, mod, modpack, Packwiz, skin, backup, sandbox and Studio functionality.
- **Future game modules**: independent packages and processes; no dependency on
  Minecraft module internals.

The Minecraft executable is now a separate Cargo package under
`modules/minecraft/`. Its executable, Packwiz engine used by that executable,
and Modrinth `.mrpack` validation source are owned by that package. This is only
the first package boundary: the legacy launcher still compiles its own Minecraft
services, GUI, event types, settings and a separate Packwiz implementation.

## Source ownership inventory

| Current source | Target owner | Required action |
|---|---|---|
| `src/args.rs` | Minecraft module | Move argument parsing used by Minecraft launch/config workflows. |
| `src/auth.rs`, `src/mojang.rs` | Minecraft module | Move Microsoft/Mojang authentication and profile APIs; use host credential mediation. |
| `src/backup.rs`, `src/sandbox.rs` | Minecraft module | Move Minecraft instance backup and launch sandbox workflows. |
| `src/instance.rs`, `src/java.rs`, `src/launch.rs`, `src/loaders.rs` | Minecraft module | Move instance lifecycle, Java management, launch and loader installation. |
| `src/modrinth.rs`, `src/mods.rs`, `src/packwiz.rs` | Minecraft module | Move source clients, mod management and the Packwiz engine. |
| `src/skin.rs` | Minecraft module | Move Minecraft skin/cape functionality. |
| `src/events.rs` | Split | Replace game-specific variants with generic host events; module results remain module-owned. |
| `src/settings.rs` | Split | Keep accent/theme/accessibility preferences in Core; move memory/offline/sandbox launch defaults to Minecraft. Preserve legacy settings compatibility. |
| `src/util.rs` | Split | Retain only genuinely generic path, logging and platform helpers; move Minecraft data-root and workflow state to module services. |
| `src/storage.rs` | Core candidate | Keep only after confirming it has no game-specific assumptions and its filesystem behaviour is tested. |
| `src/updater.rs` | Core | Keep launcher self-update functionality in the host. |
| `src/module_system/protocol.rs` | Core | Keep versioned, game-neutral transport and generic UI contribution types. |
| `src/module_system/manifest.rs`, `catalogue.rs`, `release.rs`, `installer.rs`, `registry.rs`, `manager.rs` | Core | Keep module package metadata, discovery, installation and lifecycle. |
| `src/module_system/host.rs`, `permissions.rs` | Core | Keep generic process and permission enforcement; remove game-specific RPC method knowledge. |
| `src/module_system/minecraft.rs` | Minecraft module / shared API | Move Minecraft DTOs and method identifiers out of Core. Publish only a versioned module-owned contract. |
| `src/module_system/minecraft_client.rs` | Minecraft module integration boundary | Replace the hard-coded first-party adapter with generic module discovery and module-owned UI/RPC contributions. |
| `modules/minecraft/src/packwiz.rs` | Minecraft module | Owns the Packwiz implementation used by the standalone module executable. The legacy GUI still uses the separate `src/packwiz.rs` engine; port remaining features and remove that copy after UI cutover. |
| `src/gui/module_ui.rs` | Core | Retain the generic, declarative UI renderer; it must not import game DTOs. |
| `src/gui/pages.rs`, `windows.rs`, `mod.rs` | Split | Keep the host shell and module manager; move every game screen, game state and game-specific event handler into the module. |
| `src/main.rs`, `src/bin/*` | Split | Make the Core binary game-neutral; move Minecraft CLI commands into the Minecraft module executable. |

## Portable export and migration

Portable exports are a Core capability with module-owned payloads. The initial
versioned contract lives in `src/module_system/portable.rs`:

- Full-launcher scope may include Core preferences and any selected installed
  modules, each with its own version and enabled state.
- Single-module scope contains exactly one module and cannot include Core settings.
- Module payloads are opaque to Core; a module defines logical payload names for
  settings, modpack definitions, and any additional user-selected data it supports.
- Every payload declares an archive-relative path, byte size, and SHA-256 digest.
  Paths are scoped to Core or the owning module and traversal/duplicate paths are
  rejected before extraction.
- Import must preview changes and support merge/replace policies before writing.
  Missing modules and incompatible module versions must be reported, not silently
  ignored or overwritten.
- Authentication tokens, passwords, API keys and other credentials are excluded.
  Users authenticate again on the destination installation.
- Game binaries, Java runtimes, caches and large mod files are not implicit
  payloads. A future explicit "include downloaded files" option can be added
  without making ordinary settings exports enormous.

The manifest contract is groundwork only: ZIP creation, payload collection,
import preview/transactional restore, and module export/import RPCs remain to be
implemented. Do not advertise portable export as a usable UI feature yet.

## Extraction sequence and gates

1. **Generic host boundary**
   - [x] Replace Core's hard-coded Minecraft RPC permission allowlist with opaque
     method identifiers and per-method permission declarations in each module manifest.
   - [x] Add a game-neutral installed-module client that discovers a module by stable ID and dispatches opaque RPC through manifest-enforced permission checks.
- [ ] Remove game-specific DTO imports and the Minecraft-specific client adapter from Core; the existing Minecraft adapter now delegates process/RPC transport to the generic client but remains a domain-specific wrapper.
   - [x] Define the initial generic declarative UI action dispatch path; Core validates the contribution, accepts only an action declared by that contribution, and dispatches it through manifest-enforced permissions.
   - [x] Add a validated, module-keyed UI contribution registry that supports multiple modules, module-scoped screen IDs, safe refresh and isolated removal.
   - [x] Add persistent host-owned module activation state; unrecorded modules default to enabled for upgrade compatibility.
   - [x] Enforce activation state at the generic RPC client boundary and expose enable/disable controls in the Modules screen.
   - [x] Add a game-neutral UI discovery service that skips disabled modules, validates contributions and reports per-module failures. Duplicate-version counts are derived from the initial inventory scan.
   - [x] Connect generic discovery to the host GUI: enabled module contributions are loaded asynchronously, validated, displayed in the Modules workspace and their actions dispatched through the permission-checked generic client. The Minecraft executable exposes `module.ui.describe`; the former Minecraft-specific method remains a compatibility alias.
   - [x] Promote contributed screens into dedicated module-scoped host navigation; the generic active-module workspace renders one selected contributed screen at a time.
   - [ ] Remove the remaining Minecraft-specific Studio UI loading path after its project workspace is fully migrated.
   - [ ] Complete version-aware activation when multiple versions are installed.
   - [x] Wire generic contribution discovery and action dispatch into the host GUI without relying on Minecraft-specific loading for the Modules workspace.
   - [x] Add module-scoped navigation and screen selection state outside the module-management workspace.
   - [ ] Replace the current declarative placeholder screens with complete module-owned workflows; Minecraft now declares Featured, Instances and Modpack Studio navigation entries, but these are not yet full replacements for the legacy pages.
   - [x] Connect the Minecraft Instances screen's refresh action to `minecraft.instances.list` and render the returned instance names, game versions and loaders in module-owned screen status state. The host now preserves action identity and results for generic module UI actions.
   - [x] Make action-result routing game-neutral: the generic renderer returns the selected UI element ID with its RPC action, and Core stores the response under that ID for the module's contributed status node. Removed the Minecraft-specific `minecraft.instances.list` response parser from Core.
   - [x] Add a generic module text-input control with input-token binding in action parameters; add the Minecraft module's instance metadata creation form using `minecraft.instances.create`.
   - [x] Add generic module select controls and use them for Minecraft loader selection; connect module-owned rename, duplicate, settings-read, archive export and archive import actions to the existing instance RPC methods.
   - [x] Add a generic structured data-list UI node and render Minecraft instance names, game versions and loaders as rows; connect the instance-list RPC handler to the module's existing filesystem-backed listing implementation.
   - [x] Replace metadata-only instance creation with a staged vanilla installer: resolve Mojang version metadata, download and SHA-1 verify the client, libraries (including platform native archives), asset index and asset objects, then publish the instance only after installation succeeds. The create RPC now requires network permission and supports long-running requests.
   - [x] Add Modrinth `.mrpack` installation for vanilla packs: validate the archive/manifest, download distributable files with size and SHA-1/SHA-512 verification, apply client overrides safely, install the required vanilla game files, and publish the instance atomically. Loader-based packs remain blocked until Fabric/Quilt/Forge/NeoForge installers are implemented.
   - [x] Wire release review and explicit permission consent to the staged installer; verify archive SHA-256 and packaged manifest before atomic publication. Publisher signature verification remains outstanding.
2. **Separate build/package boundary**
   - [x] Create `modules/minecraft/Cargo.toml` as an independently buildable package with its own dependency graph and executable.
   - [x] Move the module executable, its Packwiz engine and its .mrpack validator into the module package; remove the old feature-gated Core binary and duplicate module-side source files.
   - [x] Update the manual module publishing workflow and architecture checks to build/test the standalone package.
   - [x] Add `modules/minecraft/src/lib.rs` as the shared Minecraft FME library and make both the hosted module process and standalone `fme` CLI consume it; this removes duplicate source-module declarations without introducing a Core dependency.
   - [ ] Consolidate module RPC and CLI update/install orchestration behind shared, tested library operations before extracting generic filesystem and transaction services.
   - [ ] Run the updated manual architecture checks and module package build; this extraction has not yet been compiled or tested in CI.
   - Keep the existing data root and file formats readable; do not relocate or
     delete user data during extraction.
3. **Move domain services**
   - Move authentication, instance/launch, Java/loaders, mod sources, Packwiz,
     skins, backup and sandbox code with their tests.
   - Replace direct host event-bus usage with module-owned asynchronous tasks and
     protocol progress/result messages.
4. **Move complete user experience**
   - The Minecraft module supplies all navigation, account, library, browse,
     instance, settings, mods and Modpack Studio screens and workflows.
   - Preserve Microsoft authentication, Modrinth and CurseForge flows, Packwiz
     management, and all existing import/export/update/rollback operations.
5. **Remove the legacy implementation**
   - Delete Minecraft modules from Core's `main.rs` declarations and remove
     Minecraft-specific GUI state, events, settings, CLI commands and adapters.
   - No fallback path may silently execute the old in-process implementation.
6. **Prove the boundary**
   - Core builds and starts with zero modules.
   - Minecraft installs, starts and works as the sole module.
   - Two unrelated modules can coexist without cross-module state or dependencies.
   - Linux OpenGL, Linux Vulkan, Windows, upgrade, rollback and existing-data
     compatibility tests pass before release-branch integration.

## Module lifecycle groundwork

`src/module_system/lifecycle.rs` persists enabled/disabled overrides in `module-state.json` under the data root. The Modules screen now exposes the toggle, and the generic module RPC client refuses requests to disabled modules. Disabling a module does not delete its package or module-owned data. Missing entries default to enabled for compatibility with existing installations. Generic UI discovery still needs to omit disabled modules, and multiple installed versions currently require a future explicit version-selection policy.

## Completed generic-host groundwork

- RPC method names are now opaque to Core. Each module manifest can declare
  `rpc_permissions`, mapping its own method identifiers to generic host permission
  categories. Core validates method syntax, duplicate entries, duplicate grants,
  and that every operation permission is also declared for the module.
- `module.describe` and `module.ui.describe` are built-in permission-free operations. Unknown
  methods and methods absent from the manifest are denied by default.
- Permission tests now use a neutral example module and method namespace rather
  than Minecraft-specific method names.

## Current extraction status (reviewed 2026-12-21)

The modular host and first-party module have progressed beyond the original
`modular-architecture` prototype. Core's current implementation includes the
generic module process client, manifest/catalogue lifecycle, declarative UI
contributions, module-scoped navigation, activation state and per-method
permission enforcement. The Minecraft module is a separate Cargo package on
`module-repository`, currently version 0.1.33, with its own executable, shared
FME Rust library and FME CLI.

The Minecraft module source now contains operations for instance discovery and
management, settings, archive import/export, Modrinth and CurseForge modpack
search/installation, Modpack Studio project/mod operations, account authentication,
skin/cape management, and FME manifest/provider/install/import/export workflows.
The earlier 0.1.33 module CI workflow passed its Linux x86_64 tests and built
both binaries. The shared-library refactor has since triggered new CI runs;
those runs must pass before the refactor is considered build-verified.

This does not mean Minecraft has been fully extracted. The legacy Minecraft
services, state, event types, CLI commands and UI paths remain in Core as
transitional implementations. The module-backed workflows still require
end-to-end validation, and Core must not be treated as a finished game-neutral
host until the remaining source ownership violations below are removed.

Development and release branches are independent:
- `Linux-Vulkan`: Ferrum Core.
- `module-repository`: Minecraft module and FME.

The module publishing workflow currently packages the module executable for
Linux x86_64; the CI artifact additionally contains the `fme` CLI. Neither CI
success nor an RPC handler alone proves a complete user workflow. Update this
tracker after tested ownership migrations and real end-to-end validation.

## Current blocking violations

The following are still present in the Core source and block completion of the
game-neutral extraction:

- `src/main.rs` and the root package still include legacy Minecraft services and
  Minecraft CLI behaviour.
- `src/gui/` still contains legacy Minecraft pages, state and event handlers in
  addition to the generic module UI renderer and module workspaces.
- `src/events.rs` and `src/settings.rs` still contain Minecraft-specific state
  alongside generic application concerns.
- `src/module_system/minecraft.rs` and `minecraft_client.rs` remain
  first-party Minecraft-specific DTOs/adapters in Core. They are transitional;
  the long-term host boundary should be game-neutral.
- `src/packwiz.rs` remains the legacy in-process Packwiz implementation used by
  the old Studio path. Native FME and the module-owned compatibility engine exist
  separately; remove the Core copy only after the old Studio is fully replaced.
- The module is not yet the sole owner of all Minecraft user workflows. Full
  launch/runtime parity and end-to-end UI cutover remain outstanding.

Do not mark a feature extracted merely because an RPC handler or second UI panel
exists. Completion requires the module to own implementation, state and data
semantics, with Core communicating through the generic module contract.

## Current module implementation notes (reviewed 2026-12-21)

The module source includes loader-aware Minecraft installation for Vanilla,
Fabric, Quilt, Forge and NeoForge, managed Java runtime acquisition for the
supported Forge/NeoForge setup paths, compatible loader-version discovery,
Microsoft device-code authentication, account/profile and skin/cape operations,
instance management, and Modrinth/CurseForge modpack installation. These are
implementation capabilities, not a claim that every platform combination or
real-world game launch has been validated.

The hosted module process and standalone CLI now consume the same package
library for FME manifests/lockfiles, provider resolution, archive operations and
MRPack handling. This is shared code inside the Minecraft package, not an
addition to Ferrum Core. FME now provides native manifests and lockfiles,
Modrinth/CurseForge provider
resolution, verified staged downloads, update preview/application, mod pinning,
MRPack and CurseForge archive import/export, client instance integration, and a
NeoForge server deployment path. Server update/reconciliation, additional loader
support and broader end-to-end client/server testing remain open. See
[modules/minecraft/FME.md](../modules/minecraft/FME.md) for the exact CLI and
archive constraints.

The 0.1.33 module CI run passed automated Linux x86_64 tests and built both
`ferrum-minecraft-module` and `fme`. This is compile/test evidence only. The
following still require real-world validation: Microsoft sign-in with the
approved application registration, modpack installation from live provider
responses, loader installation and first launch, update/rollback behaviour, and
NeoForge server startup after the operator accepts the EULA.
