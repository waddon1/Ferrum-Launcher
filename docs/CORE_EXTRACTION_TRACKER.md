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
`module-repository`, currently version 0.1.33, with its own executable and FME CLI.

The Minecraft module source now contains operations for instance discovery and
management, settings, archive import/export, Modrinth and CurseForge modpack
search/installation, Modpack Studio project/mod operations, account authentication,
skin/cape management, and FME manifest/provider/install/import/export workflows.
The module CI workflow has passed its Linux x86_64 tests and built both module
binaries for 0.1.33 (workflow run 50821028290).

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

The following are confirmed in the current source and must be treated as unfinished:

- `src/main.rs` still declares Minecraft services and exposes Minecraft CLI
  commands; its package description is still Minecraft-specific.
- `src/gui/mod.rs` imports Minecraft account, instance, launch, Modrinth and mod
  domain types. Its App state owns game screens and workflows.
- `src/events.rs` imports Minecraft types and exposes game-specific event variants.
- `src/settings.rs` mixes global accent colour with Minecraft launch preferences.
- `src/module_system/minecraft.rs` and `minecraft_client.rs` put the first-party
  module's DTOs, method names and adapter in Core.
- `src/module_system/permissions.rs` now reads per-method permission requirements
  from `ModuleManifest::rpc_permissions`; the first-party Minecraft client and DTOs
  are still in Core and remain extraction blockers. Existing manifests without
  `rpc_permissions` fail closed for every operation except `module.describe`, so
  module packages must publish the new declarations before relying on RPC.
- `src/packwiz.rs` still contains the legacy Packwiz implementation used by the
  in-process Modpack Studio. The module now owns a separate Packwiz engine, but
  feature parity and GUI cutover are still required before deleting the Core copy.
- `src/module_system/minecraft.rs` and `minecraft_client.rs` remain game-specific
  host-side contracts/adapters in Core.
- The module executable is now a separate Cargo package, but it is not yet the sole
  owner of the Minecraft application experience. The Core GUI, CLI, events and
  settings still contain the legacy implementation.

Do not mark a row complete because an RPC wrapper or a second UI panel exists.
Completion requires the implementation and its domain state to be owned by the
target package, with Core communicating only through the generic module contract.


### Minecraft instance installation — loader-aware Modrinth imports
- Added a module-owned loader installer port based on the original launcher's `src/loaders.rs` implementation.
- Modrinth `.mrpack` installation now resolves the declared loader and records the loader's launch profile ID in instance metadata.
- Fabric and Quilt use their official profile JSON endpoints and download the profile's Maven libraries into the instance game directory.
- Forge and NeoForge use their official installer JARs and run them against the instance game directory. This path currently requires a compatible Java executable available through `JAVA_HOME` or `PATH`; managed Java runtime migration remains outstanding.
- All loader downloads require HTTPS; downloaded profile/library paths are validated and library SHA-1 values are checked when supplied.
- Vanilla instance creation remains vanilla-only; loader-aware installation is currently reached through Modrinth `.mrpack` imports.
- These changes have not yet been compiled or tested. Do not treat loader support as verified until the manual Linux build and real modpack installation checks pass.


### Regular instance loader installation wiring
- Connected the module's regular instance-creation RPC to the module-owned loader installer instead of rejecting every non-Vanilla loader.
- The Instances screen now offers Vanilla, Fabric, Quilt, Forge and NeoForge and accepts an explicit loader version for non-Vanilla installs.
- Vanilla installs retain the selected version profile ID. Modded installs first install the matching vanilla base version, then use the loader-generated profile ID in instance metadata.
- Forge/NeoForge setup now creates the `launcher_profiles.json` file expected by their official installer. Quilt library fallback uses the Quilt Maven repository.
- This is still a partial port: Forge/NeoForge currently use system Java rather than the original launcher's managed Java resolver; loader version discovery and launch are not yet migrated. No compilation or real install test has been run.


### Managed Java runtime migration
- Ported the original launcher's Eclipse Temurin JRE lookup/download workflow into the Minecraft module for Forge and NeoForge installation.
- Runtime feature selection follows Minecraft compatibility: Java 8 for versions before 1.18, Java 17 for 1.18–1.20.4, and Java 21 for 1.20.5+.
- Runtime archives are SHA-256 verified against Adoptium metadata and cached in a shared module-level `runtimes` directory rather than per-instance folders.
- If managed runtime installation fails, the module falls back to `JAVA_HOME` and then `PATH` system Java.
- This port has not been compiled or tested. Archive extraction, platform permissions, and actual Forge/NeoForge installs still require a manual Linux-Vulkan build and runtime testing.


### Compatible loader version discovery
- Ported the original launcher's `available_versions` implementation into the Minecraft module for Fabric, Quilt, Forge and NeoForge.
- Added the `minecraft.loaders.available_versions` RPC, declared its network permission, and exposed a Find compatible loader versions action in the instance creation screen.
- The result includes the selected loader, Minecraft version, compatible version list and count; users can copy a returned version into the loader-version field.
- Corrected regular instance creation to return the generated loader profile ID (rather than the requested base version ID).
- Bumped the module to 0.1.3.
- Not compiled or integration-tested yet. The returned list is currently presented as action output rather than dynamically populating the loader-version input; that UI enhancement remains open.

### Next Minecraft migration work
- Microsoft account authentication and secure token handling.
- Minecraft skin viewing and changing.


### Microsoft account and skin migration (initial backend)
- Added a Minecraft-module-owned Microsoft device-code flow: begin sign-in, display verification URI/user code, then complete sign-in by polling Microsoft until approval or expiry.
- Ported the Xbox Live → XSTS → Minecraft Services exchange and Java profile lookup. Accounts without Minecraft: Java Edition ownership are rejected.
- Microsoft refresh tokens are stored in the operating-system credential store via keyring; only the non-secret username/UUID profile is stored in the module data directory. Sign-out removes both.
- Added account status, sign-in, sign-out, profile-view, skin-upload and skin-reset RPC operations, module UI screen, manifest permission declarations and capabilities.
- Skin upload validates PNG format and exact 64×64 dimensions, supports CLASSIC/SLIM model selection, and uses the Minecraft Services profile endpoint. Profile view exposes current skin/cape metadata.
- Current implementation calls the OS credential store from the module under the declared `use_stored_credentials` permission. A future host-mediated credential broker would better match the Core credential-mediation boundary; no tokens are passed through UI state or protocol responses.
- Legacy Core authentication/skin code has deliberately not been removed. Additional original skin-library functions (saved skins, URL/username imports, cape controls) remain to be migrated before removing those Core implementations.
- Not compiled or integration-tested. Microsoft app registration approval and real account sign-in remain unverified; device-code completion can wait until approval/expiry.

- Device-code completion is non-blocking: each click checks Microsoft approval once and returns a pending state if the browser step is not finished, rather than holding the module request open for the entire device-code lifetime.


### Cape management and animated 3D player preview
- Added Minecraft Java profile cape selection and active-cape removal through Minecraft Services. The module profile action lists the account's available capes; the user can enter a cape ID to equip it.
- Added a preview-assets operation that fetches the active skin and cape textures from the profile, validates the skin texture dimensions and returns texture data for the host renderer.
- Extended the generic module UI protocol with an avatar-preview node. Core renders a textured, block-style 3D avatar using the Minecraft skin atlas and a cape texture when equipped. The avatar rotates slowly around its vertical axis and uses the profile's CLASSIC/SLIM model selection.
- Added the preview and cape controls to the Minecraft Account & Skins screen, registered RPC permissions/capabilities, and bumped the Minecraft module package/manifest to 0.1.5.
- This is an initial player renderer: outer skin layers (hat/jacket/sleeves/trousers), walking animation, camera controls and detailed preview polish remain future work. Cape rendering is a flat cape plane behind the model.
- Not compiled or runtime-tested. The Minecraft Services cape endpoints and live profile payload shape still require verification with an account that owns a cape.

- Preview geometry and skin-atlas UV coordinates are supplied by the Minecraft module; Core's avatar-preview renderer consumes generic textured box parts and does not define Minecraft model UVs or limb dimensions itself.
