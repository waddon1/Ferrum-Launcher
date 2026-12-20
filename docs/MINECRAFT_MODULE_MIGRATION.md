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
- Add a headless Minecraft module fixture that can be started by the existing host.
  The fixture currently implements module description and an empty, read-only instance
  list; it does not access real Minecraft data or perform mutations.
- Exercise the fixture through the real process host. The integration test now checks
  handshake identity, module description, instance-list response, unsupported-method
  errors, and clean termination. Additional negative tests for malformed fixture
  output, process exit, timeout, and cancellation remain outstanding.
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

- A fresh Ferrum Core installation starts without Minecraft code being required.
- The Minecraft module can be installed from the catalogue and launched by Core.
- Existing users retain their instances, accounts, settings, libraries, and runtimes.
- All current Minecraft workflows have feature-parity regression coverage.
- Module failure does not corrupt Core or another module's data.
- Linux OpenGL, Linux Vulkan, Flatpak, and Windows builds pass before release.


## First real module capability: instance discovery

The headless fixture has been replaced by the first-party `ferrum-minecraft-module` executable. It negotiates the module protocol, reports its identity and capabilities, and implements `minecraft.instances.list` by reading the existing `<Ferrum data root>/instances/*/instance.json` metadata. It uses the same `WADDON1_LAUNCHER_DIR` / `RUSTLAUNCH_DIR` overrides and platform default data-root conventions as the launcher; tests pass an explicit `--data-root` to avoid changing the test process environment. Discovery is read-only, excludes symlinked or malformed entries, sorts by instance name, and returns summaries without filesystem paths or credentials. Other Minecraft operations remain unsupported until migrated and tested.
