# Minecraft Module: Modpack Studio Migration

## Goal

Move the existing Modpack Studio and Packwiz project functionality into the
first-party Minecraft module without rewriting the Packwiz implementation or
changing the user-visible workflow prematurely. Ferrum Core remains game-neutral;
the module owns Minecraft modpack project formats, metadata, mod discovery,
dependency resolution and project operations.

## Existing implementation to preserve

The current implementation lives in:

- `src/packwiz.rs`: Packwiz project parsing, initialization, index refresh and
  validation; Modrinth and CurseForge project additions; local mod inventory;
  pinning and version selection; update checks and selective update application;
  Packwiz sync; Modrinth and CurseForge export.
- `src/gui/pages.rs`: the existing Modpack Studio UI, including project
  directory selection, project setup, mod search/addition, inventory, update
  review and export controls.
- `src/modrinth/pack.rs`: existing Modrinth pack import/update behavior.
- `src/secrets.rs`: secure storage for the CurseForge API key. The module must
  request credentials through a host-mediated secret API; it must not read the
  Core's credential store directly.
- `src/events.rs`: existing progress and inventory events. These should become
  protocol progress notifications or pollable operation status, not a dependency
  on the Core event bus.

## Migration principles

1. Keep Packwiz parsing, hashing, validation and project semantics in Rust.
2. Do not expose Ferrum GUI types, internal event types, account secrets or
   absolute internal data paths as public protocol DTOs.
3. Studio project roots are user-selected folders. The host must authorize
   filesystem access before the module can operate on them.
4. Network operations must use an explicit host-mediated network permission and
   supported source policy. CurseForge requires the user's configured API key;
   secrets must never be included in logs, manifests or RPC responses.
5. Preserve update preview and per-mod accept/cancel behavior. Never silently
   apply all discovered updates.
6. Keep Modrinth `.mrpack` export/import distinct from Packwiz project export
   and complete-instance backups.

## Delivery phases

### Phase 1 — Project foundation

- Add stable DTOs for project summary, create/open, validate and refresh.
- Add `minecraft.studio.project.open`, `create`, `validate` and `refresh`
  RPCs with explicit read/write permissions.
- Move the pure Packwiz project model and local filesystem operations into the
  module, retaining compatibility with current `pack.toml` and `index.toml`,
  including SHA-256, SHA-512, SHA-1, MD5 and Murmur2 hash formats.
- Add host adapters and tests for malformed projects, unsupported formats,
  unsafe paths and hash mismatches.

### Phase 2 — Mod inventory and editing

- Migrate local mod inventory and source metadata.
- Add and remove Modrinth and CurseForge project entries.
- Preserve pinning, aliases, metafile and version selection.
- Add explicit write and network permissions where required.
- Keep source API credentials behind a host-mediated secret request.

### Phase 3 — Update review

- Migrate update discovery and version listing.
- Return a stable preview of each proposed change.
- Support applying or rejecting each selected mod update independently.
- Preserve user changes and pinned versions.

### Phase 4 — Export and interoperability

- Migrate Packwiz refresh/sync and validation.
- Migrate Packwiz export and CurseForge export.
- Complete Modrinth `.mrpack` export and connect it to the Studio project.
- Import/export tests must cover file hashes, overrides, metadata and safe paths.

### Phase 5 — UI cutover

- Modpack Studio is a first-party feature of the Minecraft module, not a generic
  Ferrum Core feature. The module owns its project model, workflows, commands,
  validation, mod search, update review and export behavior.
- Move the Studio screen to a module-owned UI contribution/extension. Ferrum Core
  may provide the generic window, navigation and rendering host, but it must not
  retain Minecraft-specific Studio business logic or project operations.
- Keep the current Studio available until the module-owned implementation reaches
  feature parity. Only then remove the legacy Core Studio implementation.

## Feature parity checklist

- [x] Create and open Packwiz projects (initial module RPCs)
- [x] Validate Packwiz metadata and supported Packwiz index/file hashes (SHA-256, SHA-512, SHA-1, MD5 and Murmur2)
- [x] Refresh Packwiz project/index (preserves configured index and per-file hash formats)
- [x] Edit project name, author, description, Minecraft version and loader through the module RPC
- [x] Search and add Modrinth projects, including required dependencies
- [x] Search CurseForge projects and browse/add an exact compatible file
- [x] Resolve required CurseForge dependencies recursively with bounded depth and graph size
- [x] Local Packwiz index inventory, including file/hash/alias/size/existence and Modrinth/CurseForge/direct-URL source metadata from `.pw.toml` metafiles
- [x] Initial Modrinth/CurseForge/direct-URL source identification from Packwiz metafiles
- [ ] Full mod metadata, icon resolution and richer per-mod details
- [x] Pin and unpin individual Modrinth mods; pin state is stored in `.ferrum/modrinth-pins.json` outside the Packwiz index
- [x] Browse compatible Modrinth versions and add an exact selected version through the RPC (UI selection remains outstanding)
- [x] Discover compatible Modrinth updates without modifying project files
- [x] Apply or reject Modrinth updates independently through explicit per-mod RPCs
- [x] CurseForge update discovery and explicit per-mod update application
- [x] Persistent CurseForge per-mod pins; pinned mods are excluded from update discovery
- [x] Allow explicit replacement URLs for direct Packwiz URL sources, preserving custom metadata and removing stale hashes
- [ ] Automatic version discovery for direct sources where a provider exposes a trustworthy version API
- [x] Export a self-contained Packwiz project ZIP containing pack.toml, index.toml and all indexed files
- [ ] Packwiz sync
- [ ] CurseForge export
- [ ] Modrinth `.mrpack` export
- [ ] Preserve project backups/recovery behavior

## Current status

The Minecraft module owns Packwiz project open/create/validate/refresh, metadata editing,
local mod inventory, Modrinth search/addition with required dependency resolution,
persistent Modrinth pins, and Modrinth update discovery with explicit per-metafile
application. Packwiz index and file validation support SHA-256, SHA-512, SHA-1, MD5
and Murmur2. Metadata edits preserve the existing index. Modrinth addition supports
an optional exact version ID and validates it against the selected project, Minecraft
version and loader; otherwise the latest compatible release is selected.

CurseForge now supports loader/version-filtered search, compatible file browsing,
exact-file installation, recursive required-dependency resolution with bounded depth
and graph size, read-only update discovery, explicit per-metafile update application,
and persistent per-mod pins. CurseForge API keys are retrieved by Ferrum Core from
its secure credential store and passed to the module transiently only with the
`UseStoredCredentials` permission. Update application also requires network, read and
write approvals, and revalidates the selected file's project and compatibility.
Modrinth and CurseForge pin stores live under `.ferrum/` outside the Packwiz index.

The Studio UI for browsing versions, managing pins, reviewing update proposals and
approving individual changes is not yet wired. A host-process integration test now
covers direct URL update permission enforcement and the complete RPC path. Direct URL sources now support an
explicit replacement URL selected by the user; the operation checks that the original
URL has not changed, requires HTTPS, removes the old checksum rather than reusing a
stale value, preserves unrelated metafile fields, and validates the refreshed Packwiz
index. Plain URLs still have no automatic version discovery. The legacy UI remains available until
feature parity is reached. Automatic direct-source version discovery, CurseForge export, Modrinth `.mrpack` export,
backup/recovery and module-owned UI remain outstanding. The first self-contained Packwiz
project ZIP export is implemented in the standalone module; its RPC and UI integration
are the next export wiring steps. Automated builds are paused;
manual workflow dispatch remains available for deliberate validation checkpoints.
