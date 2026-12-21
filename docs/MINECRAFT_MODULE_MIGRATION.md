# Minecraft First-Module Migration

## Decision

Minecraft is Ferrum's first official game module. The existing Minecraft launcher
is the implementation to migrate, not a feature specification to reimplement.
Mass Effect Legendary Edition Multiplayer is a later independent module.

## Existing functionality to preserve

The first Minecraft module must retain the current launcher capabilities, including:

- Minecraft instance creation, import, export, removal, configuration, and launching.
- Modpack discovery and installation, including Modrinth modpacks.
- Packwiz project initialization, refresh, validation, and update handling.
- Mod and modpack discovery/update workflows, including supported Modrinth and
  CurseForge sources.
- Loader/runtime setup and Java selection/management.
- Microsoft authentication and offline-launch handling.
- Minecraft profile, skin, and related account features.
- Instance backups, pre-update restore points, rollback, and conflict checks.
- Existing sandbox and launch configuration options.

This list is a migration checklist, not permission to drop less-visible workflows.
Before moving a feature, record its current entry points, persistent files, network
dependencies, and regression tests.

## Migration rules

1. Keep the current launcher implementation working while the module boundary is
   introduced. Do not delete or disable the legacy code as an intermediate shortcut.
2. Preserve the existing data root and on-disk formats. In particular, retain
   WADDON1_LAUNCHER_DIR, RUSTLAUNCH_DIR, current Linux and Windows defaults, instance
   directories, shared assets/libraries, account metadata, and settings.
3. Move one coherent service at a time behind a game-neutral host contract. Avoid
   moving the whole GUI or all of main.rs in one commit.
4. Keep Minecraft-specific types and events inside the Minecraft module. Translate
   host-facing requests and responses at the module boundary.
5. Keep shared services in Core only when they are genuinely game-neutral, such as
   logging, HTTP transport primitives, safe file operations, module lifecycle, and
   global preferences.
6. Do not require a Minecraft module to exist for Ferrum Core to start.
7. During transition, the legacy Minecraft UI may remain the default entry point.
   Switch it to the module only after feature parity and data-compatibility tests pass.

## Suggested extraction sequence

### Phase A — establish the module contract

- Define stable Minecraft RPC method identifiers and transport DTOs without exposing
  internal GUI, event-bus, or credential types. The initial contract is documented in
  `MINECRAFT_MODULE_API.md` and implemented in `src/module_system/minecraft.rs`.
- Build the first-party `ferrum-minecraft-module` executable and start it through the existing host.
- Exercise the real module through the process host. The integration test checks handshake identity, module description, read-only instance discovery against existing metadata, unsupported-method errors, and clean termination. Additional negative tests for malformed output, process exit, timeout, and cancellation remain outstanding.
- Define the module-owned data directory while retaining access to existing
  Minecraft data through explicit compatibility paths.

### Phase B — move game-neutral infrastructure

- Identify reusable logging, download, filesystem, and settings services.
- Separate global launcher preferences from Minecraft launch defaults without
  changing existing serialized settings.
- Keep credentials in the existing secure storage integration; do not pass secrets
  through command-line arguments or log protocol payloads.

### Phase C — extract Minecraft services

Move service boundaries incrementally, beginning with low-coupling operations and
then instance/modpack workflows. Each move must preserve CLI behaviour and existing
GUI behaviour until the module can own the corresponding operation end to end.

### Phase D — move the Minecraft UI

- Add module-provided navigation and page contributions.
- Move Minecraft-specific pages only after their services are module-owned.
- Keep global settings, module management, diagnostics, and update UI in Core.

### Phase E — make the module independently installable

- Build Linux and Windows module packages.
- Publish a real manifest and release metadata to the module catalogue.
- Verify package hashes, manifest identity, platform compatibility, and protocol
  compatibility before activation.
- Test clean install, upgrade, failed upgrade rollback, disable, uninstall, and
  reinstall with existing user data.

## Completion criteria

Minecraft is considered extracted only when:

- A fresh Ferrum Core installation contains no Minecraft domain code and starts without any game module installed.
- The Minecraft module can be installed from the catalogue and supplies the complete Minecraft experience through its own module UI.
- Existing users retain their instances, accounts, settings, libraries, and runtimes.
- All current Minecraft workflows have feature-parity regression coverage.
- The Core binary, GUI, event bus, settings, CLI and dependencies contain no Minecraft-specific
  imports, routes, screens, data types or fallback implementations.
- Removing the Minecraft module leaves Ferrum Core and other installed modules usable.
- Module failure does not corrupt Core or another module's data.
- Linux OpenGL, Linux Vulkan, Flatpak, and Windows builds pass before release.


## First real module capability: instance discovery

The headless fixture has been replaced by the first-party `ferrum-minecraft-module` executable. It negotiates the module protocol, reports its identity and capabilities, and implements `minecraft.instances.list` by reading the existing `<Ferrum data root>/instances/*/instance.json` metadata. It uses the same `WADDON1_LAUNCHER_DIR` / `RUSTLAUNCH_DIR` overrides and platform default data-root conventions as the launcher; tests pass an explicit `--data-root` to avoid changing the test process environment. Discovery is read-only, excludes symlinked or malformed entries, sorts by instance name, and returns summaries without filesystem paths or credentials. Other Minecraft operations remain unsupported until migrated and tested.


## Detailed feature migration inventory

The following inventory is the parity target. A feature is not considered migrated
merely because its UI has moved; its service logic, data compatibility, error
handling, and tests must also be owned by the module.

| Feature group | Existing responsibilities to preserve | Current legacy area |
| --- | --- | --- |
| Instance lifecycle | List, create, configure, rename, remove, import, export, metadata validation | `instance.rs`, GUI Library, CLI |
| Modpack discovery | Featured packs, search, project/version selection, install, update checks and updates | `modrinth.rs`, GUI Featured/Browse, CLI |
| Mod management | Inventory, search, install/remove, source selection, dependency and file metadata, update review | `mods.rs`, GUI instance Mods |
| Modpack Studio | Project creation/editing, Packwiz metadata, mod search and selection, dependency handling, update-all review with per-mod accept/cancel | `packwiz.rs`, `mods.rs`, GUI Studio |
| Packwiz engine | Init, refresh, validate, index and lockfile handling, downloads, hashes, update and sync workflows | `packwiz.rs`, CLI, GUI Studio |
| Authentication | Microsoft device-code flow, Xbox/XSTS/Minecraft token exchange, refresh, logout, account status and offline mode | `auth.rs`, `secrets.rs`, GUI Account |
| Launch execution | Version resolution, arguments, process lifecycle, online/offline launch, per-instance overrides | `launch.rs`, `args.rs` |
| Loaders and metadata | Vanilla, Fabric, Quilt, Forge and NeoForge installation/version selection; Mojang metadata | `loaders.rs`, `mojang.rs` |
| Java/runtime | Java detection, compatible runtime selection/download, per-instance Java settings | `java.rs`, `settings.rs` |
| Skins and profile | Profile lookup, skin upload/import/preview, capes and saved skin data | `skin.rs`, GUI Account |
| Backup and recovery | Automatic pre-update backups, manual backup, restore, rollback and export/import safety | `backup.rs`, `storage.rs`, `instance.rs` |
| Sandbox | Existing experimental sandbox options and launch restrictions | `sandbox.rs`, `launch.rs` |

## Updated extraction sequence

1. **Contract and safe host activation:** finish process integration tests, add host-side
   permission enforcement before any module request, and define explicit read/write
   roots. The current permission review screen records consent but is not yet a
   security enforcement boundary.
2. **Read-only instance service:** add an adapter so the existing GUI and CLI can
   consume module instance summaries without changing user-visible behaviour. Expand
   tests to cover malformed metadata, symlinks, missing directories, and data-root
   compatibility.
3. **Instance lifecycle:** move create/configure/import/export/remove and backup
   operations behind RPC, with path validation, atomic writes, rollback and
   compatibility tests.
4. **Minecraft foundations:** move Mojang metadata, loader resolution, Java/runtime
   management and download orchestration behind module-owned services. Keep generic
   HTTP, safe filesystem primitives and logging in Core.
5. **Authentication and profile:** migrate Microsoft authentication, secure token
   refresh, account status, skins and capes. Never expose token material in RPC.
6. **Modrinth and modpack workflows:** migrate featured/search/version resolution,
   modpack installation, update checking and instance update.
7. **Packwiz and Modpack Studio:** migrate the Packwiz engine and then the complete
   Studio workflow, including per-mod update review and cancellation. Preserve
   existing project files and metadata formats.
8. **Mod management and launch:** migrate mod inventory/actions, launch execution,
   offline mode and sandbox behaviour.
9. **Module-owned UI:** move Library, Browse, Featured, Studio and Account pages to
   module contributions; keep module management, global preferences and diagnostics
   in Core.
10. **Independent release:** package and publish the completed module only after
    Linux OpenGL, Linux Vulkan, Flatpak and Windows parity tests pass.

## Core versus Minecraft ownership

Core owns module discovery/lifecycle, process supervision, protocol validation,
permission decisions and enforcement, global settings, secure secret-storage
primitives, shared download/cache primitives, logging and diagnostics. Minecraft
owns Minecraft account flows, Minecraft data formats, loaders, Java selection,
modpack and Packwiz semantics, mods, skins, game launch and Minecraft-specific UI.

## Current implementation status (reviewed 2026-12-21)

This document is a migration checklist, not a claim that every listed legacy
workflow has already moved. The Minecraft module is now a separate Cargo package
(version 0.1.33) with its own executable and FME CLI. Its source exposes module
operations for instance discovery, create/duplicate/rename/remove, settings,
archive import/export, Modrinth and CurseForge modpack discovery/installation,
Modpack Studio project and mod operations, account authentication, skin/cape
management, and FME project/manifest/provider/install/import/export operations.

Core has a generic module host, declarative UI contribution rendering, module
navigation and per-method permission enforcement. However, the legacy Minecraft
implementation still exists in Core and the module is not yet the sole owner of
the full Minecraft user experience. In particular, full instance launch/runtime
parity and complete migration of legacy UI/state/services must be verified before
the legacy paths can be removed.

The module package and FME CLI have a separate CI workflow on
`module-repository`. The module publishing workflow is manual and currently
packages the module executable for Linux x86_64; its CI artifact also contains
the `fme` CLI. See [modules/minecraft/README.md](../modules/minecraft/README.md)
and [FME status](../modules/minecraft/FME.md) for current package and engine
details. Update this checklist whenever an end-to-end workflow is verified, not
merely when an RPC handler or UI control is added.
