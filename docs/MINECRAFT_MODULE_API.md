# Minecraft Module RPC Contract

## Status (reviewed 2026-12-21)

This document describes the JSON-lines process protocol used by Ferrum Core and
the separately built Minecraft module. Core now has a generic module client and
host-side authorization path; the Minecraft-specific DTOs and adapter remain a
transitional first-party integration and are still extraction work.

The Minecraft module manifest currently declares protocol major 1, minor 0 and a
minimum Core version of 1.0.25. The development package is version 0.1.33 and
currently targets Linux x86_64. The module advertises capabilities for instance
management, Modrinth/CurseForge discovery and installation, account/skin features,
Modpack Studio operations and FME. The presence of a capability in source is not
a guarantee that the corresponding end-to-end UI workflow is complete.

The host must authorize each RPC against the installed module manifest's
`rpc_permissions` and the user's approval for that exact module version. Keep
this document aligned with both `modules/minecraft/module.json` and the method
handlers in `modules/minecraft/src/main.rs`; do not treat this initial method
list as an exhaustive list of every current RPC.

## Boundary rules

- The Core communicates with a module using method identifiers and JSON values.
- The contract must not expose Ferrum GUI types, global event enums, internal Rust
  structs, filesystem implementation details, or secret material.
- Instance identifiers are stable module-owned IDs; summaries must not expose local
  absolute paths.
- Credentials remain in the existing secure credential store. Never send access or
  refresh tokens in RPC payloads, command-line arguments, or logs.
- Core owns consent, module process lifetime, cancellation, timeouts, and diagnostics.
- The module owns Minecraft-specific validation and workflows.
- The module must not silently perform a privileged operation merely because it was
  requested. The host must enforce the corresponding permission before dispatch.
- The only public host dispatch path is `ModuleProcess::request_authorized`. It binds
  the supplied manifest to the running module ID/version, validates the permission
  store, rejects unknown methods, verifies the method's required permissions are
  declared, and requires explicit approval for that exact module version.

## Initial RPC surface

| Method | Purpose | Permission boundary |
| --- | --- | --- |
| `module.describe` | Return module identity, supported game IDs and capabilities | None |
| `minecraft.instances.list` | List safe instance summaries | Read module data |
| `minecraft.instances.remove` | Remove one selected instance after confirmation | Write module data |
| `minecraft.instances.rename` | Rename one selected instance and update its metadata | Write module data |
| `minecraft.instances.create` | Create a new instance metadata scaffold | Write module data |
| `minecraft.instances.settings.get` | Read persistent launch settings for one instance | Read module data |
| `minecraft.instances.settings.update` | Update persistent launch settings for one instance | Write module data |
| `minecraft.instances.duplicate` | Copy a complete instance tree under a new name | Write module data |
| `minecraft.instances.export` | Write a selected instance to a tar.gz archive | Read and write module data |
| `minecraft.instances.import` | Import a tar.gz archive as a new instance | Read and write module data |\n| `minecraft.modpacks.inspect` | Validate and preview a selected Modrinth `.mrpack` archive | Read module data |
| `minecraft.modpacks.search` | Search supported modpack sources | Network access |
| `minecraft.modpacks.install` | Install a selected modpack/version | Network access; write module data |
| `minecraft.instances.check_updates` | Check selected/all instances for updates | Network access; read module data |
| `minecraft.instances.update` | Update one selected instance | Network access; read/write module data |
| `minecraft.instances.launch` | Launch one selected instance | Read module data; launch game process |
| `minecraft.accounts.status` | Return signed-in status and non-secret account name | None |

Permission labels are coarse declarations at this stage. The host now enforces
method-to-permission mappings and exact-version consent before RPC dispatch. Before
any mutating operation is enabled, Core must additionally map permissions to
canonical data roots and constrain module filesystem/process access. This dispatch
check is not an operating-system sandbox.

## Request and response shapes

All RPC calls use the common protocol envelope:

- Request: `protocol`, monotonically increasing `id`, `method`, and JSON `params`.
- Response: matching `protocol` and `id`, with a tagged `success` or `error` outcome.

Initial parameter DTOs:

- `minecraft.modpacks.search`: `{ "query": string, "limit": number }`. Core must
  cap the requested limit at 100.
- `minecraft.modpacks.install`: `{ "source": string, "pack_id": string,
  "version_id"?: string, "instance_name"?: string }`. A missing version means the
  module's documented default, not an implicit change to an existing instance.
- `minecraft.instances.launch`: `{ "instance_id": string, "offline"?: boolean,
  "username"?: string, "memory_mb"?: number, "java_path"?: string,
  "sandbox"?: boolean }`. Overrides apply to this launch only and must not silently
  mutate persistent instance settings.
- `minecraft.instances.create`: `{ "name": string, "minecraft_version": string, "version_id": string, "loader": "vanilla" | "fabric" | "quilt" | "forge" | "neoforge", "loader_version"?: string }`. The module validates portable names, version fields and supported loader IDs, stages a complete legacy-compatible `instance.json`, closes staged file handles, and atomically publishes the new instance directory without overwriting an existing instance. Its success response is `{ "instance": { "name": string, "minecraft_version": string, "version_id": string, "loader": string, "loader_version"?: string } }`. This is a metadata scaffold only; it is not yet a launchable installation.
- `minecraft.instances.remove`: `{ "instance_id": string }`. The module validates the identifier, verifies the instance directory and metadata are regular non-symlink paths, checks the metadata name matches the directory, and only then removes that instance directory.
- `minecraft.instances.rename`: `{ "instance_id": string, "new_name": string }`. The module validates both portable names, refuses collisions and symlinked paths, updates the metadata name, and rolls back the metadata change if the directory rename fails.
- `minecraft.instances.duplicate`: `{ "instance_id": string, "new_name": string }`. The module copies the full instance tree into a staging directory, rejects symbolic links and special files, caps copies at 50,000 entries and 50 GiB, changes only the copied metadata name, and atomically publishes without overwriting an existing instance.
- `minecraft.instances.export`: `{ "instance_id": string, "archive_path": absolute_path }`. Writes a gzip-compressed tar archive. The module verifies instance metadata, rejects symlinks and special files, limits the source to 50,000 entries and 50 GiB, and refuses to overwrite an existing archive.
- `minecraft.instances.import`: `{ "archive_path": absolute_path, "new_name": string }`. Imports a gzip-compressed tar archive into a staging directory. Absolute paths, parent traversal, duplicate paths, links, special files and oversized archives are rejected. Expanded content is limited to 50,000 entries and 50 GiB. The imported metadata name is replaced with the requested instance name before atomic publication.
- `minecraft.instances.settings.get`: `{ "instance_id": string }`. Returns `{ "instance_id": string, "settings": { "java_path": string, "memory_mb": number | null, "min_memory_mb": number | null, "jvm_args": string, "game_args": string } }`.
- `minecraft.instances.settings.update`: `{ "instance_id": string, "settings": { "java_path": string, "memory_mb": number | null, "min_memory_mb": number | null, "jvm_args": string, "game_args": string } }`. The module validates bounds and lengths, preserves unrelated instance metadata, and stages the metadata replacement before publishing it. Memory values are limited to 256–131072 MiB and minimum heap cannot exceed maximum heap.

List operations return an `instances` array of summaries containing IDs, names,
Minecraft version, loader and optional loader/pack versions. They must not return
credentials or absolute paths. Account status returns only `signed_in` and an
optional display username.

## Error and progress behaviour

Errors use stable machine-readable codes plus safe user-facing messages. Initial
codes should include `invalid_argument`, `not_found`, `permission_denied`,
`unsupported_source`, `network_error`, `operation_cancelled`, and
`internal_error`. Do not include tokens, passwords, or full credential-bearing
URLs in messages.

Long-running operations need a subsequent protocol extension for progress and
cancellation. Until that extension is implemented, Core must apply request timeouts
and must not present a long-running operation as cancellable when it is not.

## Host-side Minecraft client

`src/module_system/minecraft_client.rs` provides host adapters for Modrinth archive inspection, instance listing,
creation, renaming, removal, and launch settings. Each discovers the installed first-party module, checks its declared
platform target, loads exact-version permission approvals, starts the module through
`ModuleProcess`, dispatches through the permission-enforcing typed RPC method, and
terminates the process after the response.

Listing and settings reads return no module result when the module is absent or
`ReadModuleData` has not been approved. Creation, renaming, removal, and settings
updates return no module result when the module is absent or `WriteModuleData` has
not been approved. Callers can retain their legacy paths without silently granting
permission. Invalid installed metadata, unsupported
platforms, permission-store errors, and process failures are surfaced as errors.

This adapter is not yet wired into the Library UI. The UI continues to use the
legacy `Instance::list` path until the module package, consent experience, and
end-to-end regression coverage are ready.

## Migration order

1. Add and test the contract DTOs without changing existing application behaviour.
2. Implement a headless fixture that answers `module.describe` and instance-list
   requests through the real process host.
3. Move read-only instance listing behind the contract.
4. Add permission-gated host adapters for instance creation, renaming, removal, duplication, archive import/export and launch settings. (Implemented.)
5. Implement safe instance archive import/export and duplication.
6. Implement real Minecraft/version/loader installation, Java/runtime handling and launch execution.
7. Move modpack, Packwiz, authentication, launch and mod-management services.
8. Move Minecraft UI pages after service parity is demonstrated.

The first real module now implements permission-gated Modrinth archive inspection, instance listing, creation, renaming, removal, duplication, archive import/export and launch-settings access. Core-side adapters are available but are not yet wired into the Library UI. Creation currently creates the compatible instance metadata scaffold; downloading Minecraft/loader files and creating a launchable installation remain later migration work.

The first real module must preserve the existing data root, instance layout,
authentication integration, and all existing Minecraft features. This contract is
not a justification to remove or rewrite legacy functionality.


## Modrinth .mrpack support (in progress)

The first implementation step is a standalone validator in
`src/module_system/mrpack.rs`. It inspects ZIP archives and validates the
`modrinth.index.json` manifest before any installer is allowed to act on it.

Current validation covers:

- Modrinth format version 1 and the Minecraft game identifier.
- Required pack identity and Minecraft dependency metadata.
- A single declared loader (Fabric, Quilt, Forge or NeoForge); no loader means
  Vanilla.
- Unique, relative file paths with traversal, drive-prefix and control-character
  rejection.
- HTTPS-only download URLs and SHA-1 or SHA-512 hash shape.
- Duplicate ZIP paths, symbolic links, entry-count, manifest-size and expanded-size
  limits.
- Inventory of files in the `overrides/` tree.

This is inspection and validation only. It does not yet download distributable
files, verify downloaded hashes, extract overrides, create a launchable Minecraft
instance, or expose an RPC/UI action. Those steps must be implemented before
claiming .mrpack import support. Export will be a separate operation that emits a
spec-compliant manifest and packages eligible overrides; it must not be confused
with a full-instance backup.


### Modrinth archive inspection RPC

`minecraft.modpacks.inspect` accepts
`{ "archive_path": "absolute-or-selected-file-path" }` and returns the
validated pack summary: pack name/version, Minecraft version, loader and loader
version, distributable-file count, override-file count, and expanded archive size.
The module rejects symlinked/non-regular input files before reading them. The
operation is read-only and requires the `ReadModuleData` permission.

This is the first user-facing module operation in the .mrpack workflow, but it is
not yet a complete importer: it does not fetch mod files, verify their downloaded
hashes, extract overrides, install the game/loader, or create a launchable instance.


## Modpack Studio migration contracts

The first UI-neutral protocol DTOs and stable method identifiers have been
introduced for Studio project open, create, validate and refresh operations.
The request DTOs use a user-selected project directory; the host must authorize
filesystem access before invoking module operations.

The initial project RPC handlers and host adapters are now implemented. Local
mod inventory is also exposed through `minecraft.studio.mods.list`. The existing
`src/gui/pages.rs` remains the authoritative UI until the Studio interface is
migrated into the Minecraft module.


## Initial Modpack Studio project RPCs

The Minecraft module now implements Packwiz project open, create, validate and
refresh operations. These are exposed as `minecraft.studio.project.open`,
`create`, `validate` and `refresh`. The host adapters enforce read approval
for opening/validation, write approval for creation, and read/write approval
for index refresh.

The module's first implementation currently supports SHA-256 Packwiz index
hashes. Other Packwiz hash formats and the full Packwiz project editing/search
workflow remain part of the migration backlog. Project paths are explicit
user-selected absolute paths; the module rejects symlink roots and symlink
traversal, and applies file-count and file-size limits.


## Microsoft authentication status

Microsoft device-code authentication has **not** been migrated into the Minecraft
module yet. The existing implementation remains in Core's `src/auth.rs` and uses
the Microsoft OAuth device-code flow followed by Xbox Live, XSTS and Minecraft
Services token exchange.

The migration must move the complete account lifecycle into the Minecraft module:
device-code start/poll, Xbox/XSTS/Minecraft token exchange, secure refresh-token
storage via a host-mediated secret API, refresh, account status, logout and offline
mode. Tokens must never be returned in RPC payloads or written to module logs.
The UI should receive only safe status/profile DTOs and device-code instructions.
