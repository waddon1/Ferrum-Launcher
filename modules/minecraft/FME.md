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
- a native lockfile model with pinned provider versions, HTTPS download URLs, SHA-256 checksums, file sizes and safe destination paths;
- APIs to construct a lockfile from provider-resolved artifacts and serialize it as TOML;
- a provider-neutral resolution result model and initial Modrinth adapter in `src/fme_resolver.rs`;
- exact pinned-version resolution with project/version identity checks, Minecraft version and loader compatibility checks, HTTPS artifact URL validation, safe filename checks and provider integrity metadata;
- a `fme.resolve.modrinth` module RPC that resolves a supplied native manifest.
- manifest-to-lock consistency checks, including exact manifest-byte SHA-256 matching;
- installed-artifact verification that rejects symlinks and checks every file's size and SHA-256;
- `fme.lock.validate` and `fme.lock.verify_files` module capabilities;
- CLI commands `fme manifest validate <path>`, `fme lock validate <manifest> <lock>` and `fme lock verify <manifest> <lock> <instance-directory>`.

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

The manifest pins exact provider versions. The lockfile pins resolved HTTPS URLs, SHA-256 hashes, file sizes and destinations. It is tied to the exact manifest bytes, so editing the manifest requires re-resolving and regenerating the lock.

## Planned implementation sequence

1. Native manifest and validation (started).
2. Provider-neutral resolver and initial Modrinth adapter (started; exact pinned versions resolve through the module RPC).
3. Verified staged downloads that compute SHA-256 and feed the native lockfile builder. Modrinth does not currently provide SHA-256 consistently, so FME must calculate it from downloaded bytes.
4. Required transitive dependency pinning and then the CurseForge adapter using the same resolver contract.
5. MRPack and CurseForge archive importers that translate into the native model.
6. Live client-instance synchronization with staging, rollback and preservation of unmanaged files.
7. Server export, prioritising NeoForge.
8. Optional Packwiz import/export compatibility.
9. Expand the initial `fme` CLI with provider search/install, import, update and server commands.

The CLI currently provides help, version reporting, manifest validation, manifest/lockfile consistency validation and verification of installed files against a lockfile. Modrinth metadata resolution is implemented for explicitly pinned dependencies. Required transitive dependencies are reported as `required_not_pinned` notices rather than silently selected; optional and incompatible relationships are also surfaced. CurseForge resolution, SHA-256 verified downloads, lock generation from downloaded artifacts and installation are not implemented yet. The current module remains hosted by Ferrum and continues to expose its existing Minecraft capabilities while FME is built incrementally.
