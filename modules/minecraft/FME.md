# Ferrum Modpack Engine (FME)

FME is the modpack engine being developed inside the Ferrum Minecraft module. It is a first-party implementation, not a Packwiz wrapper or dependency.

## Architecture rules

- FME owns its native manifest, dependency model, validation, resolution and installation lifecycle.
- Modrinth and CurseForge are provider adapters. Their project and version identifiers are preserved as provider metadata.
- MRPack and CurseForge archives are import/export formats, not the internal source of truth.
- Packwiz is optional interoperability only. FME must remain fully functional when Packwiz files and tools are absent.
- The engine is kept behind a module boundary so it can later be extracted into a separate crate or repository without changing its data model.
- Ferrum UI code should call engine operations through the module interface rather than reimplementing provider or installation logic.

## Current implementation

`src/fme.rs` introduces the first native model:

- versioned `Manifest` and pack metadata;
- Minecraft target and loader selection, with NeoForge represented explicitly;
- provider-qualified mod dependencies with exact version IDs;
- client/server/both side metadata;
- validation for identifiers, duplicate dependencies and unsafe destination paths;
- a `fme.manifest.validate` module capability for validating manifest TOML;
- an initial `fme` binary with `fme manifest validate <path>`.

The initial manifest filename is `ferrum-modpack.toml`. Schema version 1 is deliberately small and does not yet promise backwards compatibility.

## Native manifest example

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

[[mods]]
provider = "modrinth"
project_id = "example-project"
version_id = "example-version"
path = "mods/example-mod.jar"
side = "both"
required = true
```

The manifest pins exact provider versions. A future lockfile will record resolved download URLs, hashes, file sizes and provenance so installs can be reproduced without making the manifest depend on mutable "latest" versions.

## Planned implementation sequence

1. Native manifest and validation (started).
2. Provider-neutral resolver and lockfile with SHA-256 verification.
3. Modrinth provider and install/update pipeline.
4. CurseForge provider and install/update pipeline.
5. MRPack and CurseForge archive importers that translate into the native model.
6. Live client-instance synchronization with staging, rollback and preservation of unmanaged files.
7. Server export, prioritising NeoForge.
8. Optional Packwiz import/export compatibility.
9. Expand the initial `fme` CLI with provider search/install, import, update and server commands.

The CLI currently provides help, version reporting and native manifest validation. Provider installation and import commands are not implemented yet. The current module remains hosted by Ferrum and continues to expose its existing Minecraft capabilities while FME is built incrementally.
