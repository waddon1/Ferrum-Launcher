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
- per-mod `pinned` update policy, defaulting to `false` for existing manifests;
- validation for identifiers, duplicate dependencies and unsafe destination paths;
- a `fme.manifest.validate` module capability for validating manifest TOML;
- a native lockfile model with pinned provider versions, HTTPS download URLs, SHA-256 checksums, file sizes and safe destination paths;
- APIs to construct a lockfile from provider-resolved artifacts and serialize it as TOML;
- a provider-neutral resolution result model and initial Modrinth adapter in `src/fme_resolver.rs`;
- exact pinned-version resolution with project/version identity checks, Minecraft version and loader compatibility checks, HTTPS artifact URL validation, safe filename checks and provider integrity metadata;
- a `fme.resolve.modrinth` module RPC that resolves a supplied native manifest;
- concurrent staged downloads (up to four at a time), size checks and SHA-1/SHA-512 provider hash verification where available;
- locally calculated SHA-256 verification for every downloaded artifact;
- publication of verified artifacts and a native lockfile, with rollback of newly published files if the installation fails;
- a `fme.install.modrinth` module RPC and `fme install <manifest> <instance-directory>` CLI command.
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
pinned = false
```

The manifest pins exact provider versions. The lockfile pins resolved HTTPS URLs, SHA-256 hashes, file sizes and destinations. It is tied to the exact manifest bytes, so editing the manifest requires re-resolving and regenerating the lock.

## Planned implementation sequence

1. Native manifest and validation (started).
2. Provider-neutral resolver and initial Modrinth adapter (implemented for exact pinned versions).
3. Concurrent staged downloads, provider-hash checks, SHA-256 calculation and native lock generation (implemented).
4. Complete transitive dependency resolution and CurseForge adapter using the same resolver contract.
5. MRPack and CurseForge archive importers that translate into the native model.
6. Live client-instance synchronization with staging, rollback and preservation of unmanaged files.
7. Server export, prioritising NeoForge.
8. Optional Packwiz import/export compatibility.
9. Expand the initial `fme` CLI with provider-specific add operations, provider-independent removal and update operations, import, update and server commands.

The CLI provides help, version reporting, manifest validation, lockfile validation and installed-file verification. It also supports `fme install <manifest> <instance-directory>` for Modrinth dependencies, `fme modrinth search <query>` for provider-specific project discovery, and `fme mods list` for listing the combined provider-neutral mod collection in the current project, plus `fme mods pin <project-id|path>` and `fme mods unpin <project-id|path>` for per-mod update control, with `fme mods update-policy` to inspect eligibility and `fme update check [--include-pinned]` and `fme update preview [--include-pinned]` to preview compatible Modrinth updates without modifying the manifest or installed files. CurseForge and direct-file entries are reported as not checked until their update adapters are implemented. Pinned mods are excluded from automatic update operations; unpinning restores normal update eligibility. Pin state is stored in the native manifest, and pin/unpin refreshes the existing lockfile manifest digest without changing the locked artifact. The provider-first command namespace is the intended interface: `fme modrinth ...` and `fme curseforge ...`, while `fme mods ...` operates across providers. The install operation resolves exact pinned versions, refuses to proceed when required dependencies are not pinned, downloads up to four artifacts concurrently into a staging directory, checks expected sizes and provider SHA-1/SHA-512 hashes when supplied, calculates SHA-256, and writes the native lockfile. Existing destination files and existing lockfiles are not overwritten. If publishing fails, newly published files are removed. Progress is currently reported at operation level rather than as per-file byte progress. CurseForge resolution, update-in-place support and live UI progress events remain future work. The current module remains hosted by Ferrum and continues to expose its existing Minecraft capabilities while FME is built incrementally.
