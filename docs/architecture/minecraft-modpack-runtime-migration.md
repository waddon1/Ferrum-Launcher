# Minecraft modpack runtime migration boundary

## Final ownership

FME is removed completely from installed Minecraft modpack instance management. This is a hard architectural boundary, not a preference or an optional backend switch.

Theseus is the sole runtime for installed Minecraft modpack instances:

- Modpack installation and import where supported by Theseus.
- Installed modpack library and instance metadata.
- Minecraft/loader installation and repair.
- Instance settings and lifecycle (rename, duplicate, delete, export where supported).
- Installed content inventory and mod/resource-pack enable, disable, add, remove and update operations.
- Modpack-level update detection, preview and explicitly approved application.
- Minecraft launch and process lifecycle.

Ferrum Core owns the UI, permissions, account handoff where required, runtime supervision and the Ferrum-facing RPC contract.

FME remains for individual-mod provider integrations (Nexus Mods and supported CurseForge workflows) and Ferrum Modpack Studio authoring/export workflows. FME project/lockfile structures must not be treated as the source of truth for a Theseus-managed installed modpack.

## Legacy endpoints to retire

The current Minecraft module still contains pre-migration handlers. They are transitional and must not remain the final instance-management implementation.

| Current endpoint family | Migration |
| --- | --- |
| `minecraft.modpacks.install*` | Replace with Theseus pack preview/install jobs. Do not route Modrinth or imported modpacks through FME. |
| `minecraft.instances.list` | Replace with Theseus instance listing and a Ferrum-owned view model. |
| `minecraft.instances.create/duplicate/remove/rename` | Replace with Theseus instance lifecycle APIs. |
| `minecraft.instances.settings.*` | Replace with Theseus instance settings APIs, preserving Ferrum-specific global preferences separately. |
| `minecraft.instances.export/import` | Replace with supported Theseus import/export workflows. |
| `minecraft.instances.mods.*` | Replace with Theseus content APIs. Never manage pack-installed mods through FME or a parallel Packwiz instance store. |
| `minecraft.instances.fme.*` | Remove entirely after the new content manager is wired and tested. |
| `minecraft.instances.modpack.check_updates` | Replace with Theseus pack-link/update metadata and Ferrum's approval-gated update preview. |

The old handlers should only be removed after their Theseus replacements pass functional tests. During migration, the UI must not expose the legacy endpoints as an alternative installed-pack manager.

## FME scope retained

Keep FME provider adapters and Modpack Studio workflows that are genuinely authoring/provider tasks, including supported Nexus Mods and CurseForge individual-mod discovery, version selection, download and installation into supported authoring destinations. Keep authoring manifests, validation, export and lockfiles for Modpack Studio where needed.

Do not use FME to resolve or install the dependency graph of an installed Minecraft modpack. Do not allow FME to independently update, enable, disable, remove or replace files inside a Theseus-managed instance.

## Migration and safety

- Do not automatically convert or delete existing FME-managed directories.
- Inventory existing installations and present an explicit migration/import action.
- Import into a new Theseus-managed instance using supported upstream import workflows; verify files and metadata before offering launch.
- Preserve worlds, saves, configs, screenshots and user data. Back up before any migration that can modify existing files.
- Keep modpack-managed content locked to its parent pack's version. Independent mod update checks remain user-initiated and cannot bypass the pack update workflow.
- Keep the pack-level update policy: detect automatically, preview changes, require explicit approval, then apply.

## Privacy and application-service gate

The audited Theseus revision defaults its analytics setting to enabled in the initial database schema, and its state startup initialises Modrinth analytics and application background services. Ferrum must patch or configure these behaviours before shipping: no silent Modrinth analytics, installation identifiers, Discord RPC, friends/presence or ads. Ferrum-owned telemetry must be independently opt-in and use Ferrum's declared endpoint. Changing settings after Theseus state initialisation is too late to prevent startup analytics.

## Current prototype boundary

The `theseus-runtime` crate is a persistent Linux sidecar pinned to an exact upstream Theseus source revision. It currently exposes a private Unix-socket JSON-lines bridge for health, listing, Modrinth pack installation and install-job lifecycle. The Minecraft module has not yet been switched over to these operations. The bridge and its build must pass CI before it is wired into user-facing flows.


## Runtime idle policy

The persistent Theseus sidecar shuts down after 60 seconds without activity, but only when no client connections, installation jobs, or Minecraft game processes remain. The idle check runs every 10 seconds, so shutdown occurs shortly after the one-minute threshold.
