# Ferrum Modpack Engine (FME)

FME is the native modpack engine for Ferrum Minecraft. It owns the internal project format, provider resolution, dependency graph, installation lockfile, integrity checks, update policy and archive interoperability. Packwiz is not an FME dependency and is not the source of truth for native Ferrum instances.

## Architecture

- Native projects use `ferrum-modpack.toml` and `ferrum-modpack.lock`.
- Modrinth and CurseForge are provider adapters. Provider IDs and exact version/file IDs are retained in the manifest.
- MRPack and CurseForge ZIP are import/export formats only. Neither is an internal project format.
- Native instance manifests and lockfiles live in the instance's actual game directory (`.minecraft/`). Managed mod files therefore resolve to paths such as `.minecraft/mods/example.jar`.
- The launcher calls FME through the Minecraft module protocol. Provider resolution and installation remain in the Rust module, not in the UI.
- Packwiz source files remain in the Minecraft host module only for explicit legacy project compatibility and conversion. The standalone `fme` CLI and native FME archive adapters compile without the Packwiz module.

## Native manifest

The initial manifest filename is `ferrum-modpack.toml`. Schema version 1 is deliberately small and does not yet promise backwards compatibility.

```toml
schema = 1

[pack]
id = "example-pack"
name = "Example Pack"
version = "1.0.0"
authors = ["Pack Author"]

[minecraft]
version = "1.21.11"
loader = "neoforge"
loader_version = "21.1.1"

[[mods]]
provider = "modrinth"
project_id = "example-project"
version_id = "example-version"
path = "mods/example-mod.jar"
side = "both"
required = true
pinned = false
```

The manifest pins exact provider versions. The lockfile records resolved HTTPS URLs, SHA-256 hashes, file sizes and destinations, and is tied to the exact manifest bytes. Editing the manifest invalidates the lock until it is resolved and installed again.

## Implemented engine capabilities

- Versioned native manifest and lockfile models with schema, identifier, duplicate dependency and safe-path validation.
- Minecraft targets with Vanilla, NeoForge, Fabric, Quilt and Forge loader metadata, including exact loader versions.
- Provider-qualified dependencies with exact version IDs, client/server/both side metadata and per-mod update pins.
- Modrinth and CurseForge provider resolution, including recursive required-dependency expansion and compatible version selection.
- Instance-level FME management exposes dependency removal and required/optional plus pinned/unpinned policy controls.
- When an installed instance manifest is edited, FME preserves the exact previous manifest alongside its lockfile. The install/update operation verifies that previous manifest and every old managed file, downloads and verifies the new set in a staging directory, then transactionally replaces changed managed files, removes obsolete managed files, and publishes the new lockfile. Unmanaged destination collisions are refused; a failed publish rolls back replaced files. Existing installations without a trustworthy previous-manifest snapshot are refused for automatic reconciliation.
- Native FME Modrinth and CurseForge catalog search and compatible version listing. Search results are filtered to the project's Minecraft version and loader; exact provider project and version/file IDs are then stored in the native manifest.
- Modpack Studio provider results support row actions: choose a project to load compatible versions, then choose a version to add it to the manifest. The provider response supplies a default `mods/<filename>` install path; the manifest remains editable for side and required/optional policy.
- Concurrent staged downloads, provider hash verification where available, locally calculated SHA-256, lockfile generation and rollback of newly published files on installation failure.
- Installed-file verification that rejects symbolic links and checks file sizes and SHA-256 hashes.
- Update discovery, preview and CLI update application. Pinned mods are excluded unless explicitly overridden.
- Native MRPack import and export.
- Native CurseForge ZIP import and export.
- Module RPC operations for manifest validation, dependency resolution, project installation, archive import/export and lock verification.
- A standalone `fme` CLI for manifest/lock validation, install, provider search, CurseForge add, mod listing and pinning, update discovery/application, and archive import/export.
- New Minecraft instances are created with a valid empty FME manifest in `.minecraft/ferrum-modpack.toml`.
- Featured Modrinth modpack installation imports the MRPack directly into FME, resolves exact provider versions, installs and verifies managed files, and writes the FME lockfile. It no longer creates a Packwiz project.
- Client instance installation excludes server-only MRPack dependencies and applies shared/client overrides to the game directory.
- Older instances without an FME manifest are migrated lazily when their FME instance manager is opened; existing unmanaged mods are not silently adopted into the manifest.
- Repeated instance install requests verify an existing valid lockfile and installed files rather than attempting to overwrite them.

## Archive interoperability

### MRPack

- Imports `modrinth.index.json`, pack metadata, Minecraft version and supported loader version.
- Uses Modrinth hash lookup to recover exact project/version identities for distributable files.
- Preserves distributable file paths and client/server environment metadata.
- Extracts shared, client and server overrides into the native project layout with archive path and size protections.
- Exports a format-version 1 MRPack index from verified locked artifacts, including hashes, URLs, sizes and environment restrictions.
- MRPack export refuses CurseForge-managed entries because their authenticated CDN URLs cannot be guaranteed to work in third-party MRPack installers.

### CurseForge

- Imports `manifest.json`, Minecraft version, loader metadata and exact project/file IDs.
- Resolves declared files through the CurseForge API and uses the configured credential provider in the launcher.
- Extracts the configured overrides folder with archive path and size protections.
- Exports exact CurseForge project/file IDs from the FME manifest and lockfile.
- CurseForge export requires all managed entries to be CurseForge entries and refuses client/server-only restrictions that the format cannot represent.
- API credentials are never written to manifests, lockfiles or exported archives. CurseForge CDN credentials are only sent to approved CurseForge hosts.

### Export requirements

Exports require a valid manifest, a matching lockfile and all managed files present and verified in the same project directory. Imported projects must be resolved and installed before export. Export refuses to overwrite an existing destination and validates output paths and project override trees.

## Minecraft instance integration

- Instance creation installs Minecraft and the selected loader first, then creates the FME manifest inside the resulting `.minecraft` game directory.
- The instance metadata identifies FME as its modpack engine.
- Instance listing exposes whether an FME manifest is present.
- The instance mod-management UI now inspects the native manifest and offers FME resolve/install against the real game directory.
- Older instances are given a native manifest when first opened through the FME instance manager. Existing mods remain unmanaged until they are explicitly added through FME.

The current instance integration is a foundation, not yet a complete live mod manager. Instance-level provider search/add, remove, pin/unpin and update-in-place actions still need to be connected to FME. Modpack Studio currently accepts exact provider IDs for adding a mod; in-app provider search and version selection still need native FME adapters. Re-running installation over an existing managed installation verifies the existing lock rather than replacing it; use the CLI update workflow only where its manifest/lock requirements are met.

## CLI

```bash
fme manifest validate ferrum-modpack.toml
fme lock validate ferrum-modpack.toml ferrum-modpack.lock
fme lock verify ferrum-modpack.toml ferrum-modpack.lock ./instance
fme install ferrum-modpack.toml ./instance

fme modrinth search sodium
fme curseforge search sodium
fme curseforge versions <project-id>
fme curseforge add <project-id|name|slug> [file-id]

fme mods list
fme mods pin <project-id|path>
fme mods unpin <project-id|path>
fme mods update-policy
fme update check
fme update preview
fme update apply ./instance

fme import mrpack pack.mrpack ./my-pack
fme import curseforge pack.zip ./my-pack
fme export mrpack ./my-pack ./my-pack.mrpack
fme export curseforge ./my-pack ./my-pack.zip
```

CurseForge CLI operations use `CURSEFORGE_API_KEY` or the configured build-time fallback. The launcher module reads the saved credential from the operating-system credential store. Build-time embedding is only a convenience mechanism; keys in distributed binaries can be extracted, so Ferrum must use an authorised key with appropriate quotas and should move to a backend credential service if stronger protection is required.

## Remaining migration work

Packwiz is still compiled into the Minecraft host module and its legacy Modpack Studio RPCs remain available. They are explicitly labelled as legacy compatibility in the UI. The native FME editor now supports basic project and dependency management, but native provider search/version selection, update-in-place reconciliation, and native FME server export have not yet replaced the corresponding legacy workflows.

The next FME work should complete provider-first mod add/remove/optional management in Modpack Studio and in instances, connect pin and update operations to the UI, add safe update-in-place for installed instances, and replace the Packwiz server-export pipeline with a native FME server export that prioritises NeoForge.

## Verification status

The latest source changes have not yet been compiled or tested in CI. Treat the integration as unverified until the Minecraft module and the `fme` binary both build and their tests pass on the supported platforms.
