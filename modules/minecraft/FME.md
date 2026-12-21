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
- a provider-neutral resolution result model with Modrinth and CurseForge adapters in `src/fme_resolver.rs`;
- exact pinned-version resolution with project/version identity checks, Minecraft version and loader compatibility checks, HTTPS artifact URL validation, safe filename checks and provider integrity metadata;
- a `fme.resolve.modrinth` module RPC that resolves a supplied native manifest;
- concurrent staged downloads (up to four at a time), size checks and provider SHA-1/SHA-512/MD5 hash verification where available;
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
4. Recursive required-dependency expansion for Modrinth and CurseForge (implemented; exact compatible provider versions are added to the native manifest before installation).
5. MRPack and CurseForge archive importers that translate into the native model.
6. Live client-instance synchronization with staging, rollback and preservation of unmanaged files.
7. Server export, prioritising NeoForge.
8. Optional Packwiz import/export compatibility.
9. Expand the initial `fme` CLI with provider-specific add operations, provider-independent removal and update operations, import and server commands (in progress).

The CLI provides help, version reporting, manifest validation, lockfile validation and installed-file verification. It also supports `fme install <manifest> <instance-directory>` for mixed Modrinth and CurseForge dependencies, `fme modrinth search <query>` and `fme curseforge search <query>` and `fme curseforge versions <project-id>` for provider-specific discovery/version browsing, and `fme curseforge add <project-id|name|slug> [file-id]` for adding the latest compatible release or an explicitly selected file, and `fme mods list` for listing the combined provider-neutral mod collection in the current project, plus `fme mods pin <project-id|path>` and `fme mods unpin <project-id|path>` for per-mod update control, with `fme mods update-policy` to inspect eligibility and `fme update check [--include-pinned]` and `fme update preview [--include-pinned]` to preview compatible Modrinth and CurseForge updates without modifying the manifest or installed files, plus `fme update apply <instance-directory> [--include-pinned]` to apply available updates to an existing, lock-verified installation. CurseForge operations use one shared credential provider: `CURSEFORGE_API_KEY` overrides the build-time `FERRUM_CURSEFORGE_API_KEY` default. Release builds can supply the latter through the build environment, so users do not need to configure a key. The credential is never written to manifests or lockfiles. Build-time embedding is only a convenience mechanism; keys in distributed binaries can be extracted, so Ferrum must use an authorised key with appropriate quotas and plan to migrate to a backend credential service if stronger protection is required. CurseForge CDN downloads attach `x-api-key` only to approved `forgecdn.net` and `curseforge.com` hosts; credentials are not sent to arbitrary artifact hosts. Pinned mods are excluded from automatic update operations; unpinning restores normal update eligibility. Pin state is stored in the native manifest, and pin/unpin refreshes the existing lockfile manifest digest without changing the locked artifact. The provider-first command namespace is the intended interface: `fme modrinth ...` and `fme curseforge ...`, while `fme mods ...` operates across providers. The install operation resolves exact pinned versions, refuses to proceed when required dependencies are not pinned, downloads up to four artifacts concurrently into a staging directory, checks expected sizes and provider SHA-1/SHA-512 hashes when supplied, calculates SHA-256, and writes the native lockfile. Existing destination files and existing lockfiles are not overwritten. If publishing fails, newly published files are removed. Progress is currently reported at operation level rather than as per-file byte progress. CurseForge project search, project-name/ID addition, latest compatible file selection, explicit file selection, exact file resolution, download URL lookup, dependency notices and update discovery are implemented. Required dependencies from both providers are recursively selected using the target Minecraft version and loader. Modrinth prefers compatible releases, then beta, then alpha; CurseForge prefers compatible release files and falls back to the newest compatible file when no release is listed. Exact selected provider version/file IDs are written into the manifest before installation, preserving reproducibility. Explicit manifest pins take precedence; conflicting exact requirements fail rather than silently changing versions. Update-in-place is implemented in the CLI using isolated verified downloads, managed-file backups, rollback on publication failure and lockfile regeneration; it refuses to replace unmanaged files. Update application through the module RPC and live UI progress events remain future work. CurseForge archive import/export remains future work. Direct-file provider resolution is also not implemented yet. The current module remains hosted by Ferrum and continues to expose its existing Minecraft capabilities while FME is built incrementally.
