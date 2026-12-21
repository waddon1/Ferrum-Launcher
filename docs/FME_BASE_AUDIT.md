# Ferrum Mod Engine Base: initial code audit

**Audit date:** 2026-12-21  
**Audited branch:** `module-repository` at `95491eb11e557cd64246adfc7216bb47d6cb369ea3b9a4dbc6088d1c47d80d5b`  
**Core comparison branch:** `Linux-Vulkan` at `5e437d4d8237727101742e89560585b5fc707881ddd0161bed3da184a229aadd`  
**Status:** Static source audit; no code has been moved and no runtime behaviour is being claimed as validated.

## 1. Executive assessment

The current Minecraft FME contains useful reusable foundations, but it is not yet a game-neutral engine. Its native model, resolver, archive adapters and installation workflows are interleaved at several boundaries.

The strongest candidates for reuse are:

1. Manifest/lockfile validation patterns and exact-manifest lock binding.
2. Safe relative-path and filename validation.
3. SHA-256 calculation and verified-file inspection.
4. Staged installation, collision checks, atomic publication and rollback patterns.
5. Provider-neutral resolved-artifact and dependency-resolution contracts (after removing Minecraft assumptions).
6. Update preview/pin policy patterns, once expressed independently of Minecraft version and loader semantics.

The weakest candidates for direct extraction are:

- Minecraft target and loader models.
- Modrinth/CurseForge API clients in their current form.
- MRPack and CurseForge modpack archive import/export.
- Minecraft client/server installation and runtime setup.
- Packwiz compatibility code.
- Minecraft-specific update compatibility selection.

These should remain in the Minecraft module or become provider/game-specific adapters over shared interfaces.

**Recommendation:** Do not copy the current FME files wholesale into Core. Establish a small shared FME Base contract and reusable library first, then migrate only deterministic, well-tested primitives. Keep provider adapters, game policies and game-specific workflows in modules.

## 2. Current FME source inventory

| Source | Current responsibility | Reuse assessment | Initial disposition |
|---|---|---|---|
| `fme.rs` | Native TOML manifest, lockfile, dependencies, validation, SHA-256 and installed-file verification | Mixed: validation, lock and integrity patterns are generic; manifest target, loader and provider enums are Minecraft-shaped | Split generic contracts/integrity from Minecraft schema |
| `fme_resolver.rs` | Modrinth and CurseForge APIs, compatibility filtering, dependency expansion, artifact metadata and download/lock workflow | Mixed: resolved-artifact contract is reusable; current resolver is provider- and Minecraft-aware | Keep adapters in module; extract provider-neutral contracts |
| `fme_archive.rs` | MRPack and CurseForge ZIP import/export, overrides, staging and archive safety | Mostly Minecraft ecosystem-specific; staging and archive safety patterns are reusable | Keep format adapters in module; extract tested archive/path primitives |
| `fme_server.rs` | NeoForge server runtime deployment and server-side mod installation | Game/loader-specific | Keep in Minecraft module |
| `bin/fme.rs` | Standalone FME CLI, provider search, update check/apply, mod pinning and archive commands | CLI orchestration and provider calls are not Core responsibilities | Keep CLI in module; move reusable operations behind shared APIs |
| `installer.rs` | Vanilla Minecraft, loader and modpack installation | Minecraft-specific | Keep in module |
| `mrpack.rs` | Modrinth pack format validation and parsing | Minecraft ecosystem-specific | Keep as a format adapter |
| `packwiz.rs`, `packwiz_import.rs` | Legacy Packwiz project compatibility/conversion | Minecraft-specific compatibility | Keep isolated; do not make Packwiz a Core dependency |

### Important current model constraints

The native FME model currently hardcodes:

- `MinecraftTarget` as the manifest target.
- `Loader` values for Vanilla, Forge, Fabric, Quilt and NeoForge.
- `Provider` values for Modrinth and CurseForge.
- Minecraft-specific compatibility filtering in provider resolution.

The lockfile is more reusable than the manifest: it binds exact manifest bytes to a list of provider-qualified artifacts, destinations, HTTPS URLs, sizes and SHA-256 hashes. However, its current identity fields (`project_id`, `version_id`, provider enum) still assume a catalogue-style mod source.

The existing `ResolvedArtifact` is a promising intermediate contract, but its `Provider` type and current resolver implementation still tie it to Minecraft providers.

## 3. Candidate shared components

### A. Strong candidates for FME Base

| Component | Why it generalises | Required work before extraction |
|---|---|---|
| Safe path validation | Every game module must reject traversal, absolute paths and unsafe destinations | Consolidate duplicated validators; define platform-neutral path rules and tests |
| Hash/integrity utilities | Mods and archives need consistent integrity verification | Standardise algorithms, streaming support and error types |
| Lock/receipt model | Any managed installation needs a record of exact files and their provenance | Replace Minecraft-specific dependency identity with generic artifact/source identity |
| Manifest validation framework | Schema versioning, strict parsing and field-level diagnostics apply across games | Keep game-specific manifest schemas separate; share validation primitives |
| Verified file inventory | Detect missing, modified, unexpected or unsafe managed files | Define policy for symlinks, case sensitivity, permissions and unmanaged files |
| Transaction/staging primitives | Safe installation, update and rollback are cross-game concerns | Extract only after testing failure recovery and filesystem edge cases |
| Update policy primitives | Pinning, preview and explicit application are reusable concepts | Separate policy from provider-specific version selection |

### B. Candidates that should be shared as Core services or stable interfaces

| Capability | Suggested ownership |
|---|---|
| Download transport, progress, cancellation and retry policy | Core service or shared library behind a stable interface |
| Credential storage and secret mediation | Core host service; modules must not store credentials in manifests/locks |
| Cache/index metadata | Core service where data is cross-module; module-specific cache policy remains module-owned |
| Archive extraction safety limits | Shared library/service; format interpretation remains in each module |
| Installation transaction coordination | Shared primitive/service; module supplies the file plan and game policy |
| Logging and diagnostics | Core host facilities with module-scoped context |

### C. Keep game-specific

- Game installation detection and repair.
- Game versions, loaders, runtime acquisition and launch arguments.
- Mod destination rules and special installers.
- Load order and plugin ordering.
- Game-specific compatibility/version filtering.
- MRPack and CurseForge modpack format interpretation.
- FOMOD and other game-specific installer formats.
- Server runtime setup and deployment.
- Game-specific profile/configuration semantics.

## 4. Existing Core overlap

The Core branch already includes several dependencies that also appear in the Minecraft module: `reqwest`, `serde`, `serde_json`, `toml`, `sha1`, `sha2`, `zip`, `flate2`, `tar`, `tokio`, `keyring`, `base64` and `md-5`.

This overlap is not, by itself, evidence that the functionality belongs in Core. The Core package still contains transitional legacy Minecraft functionality, as documented in `CORE_EXTRACTION_TRACKER.md`. Dependency cleanup should follow source ownership cleanup, not precede it.

Core's current `src/storage.rs` is a narrow file-copy helper (reflink where supported, ordinary copy otherwise); it is not yet a general mod installation/storage engine.

Core's `src/module_system/portable.rs` is a game-neutral export manifest and payload validation contract. It deliberately treats module payloads as opaque and is not an FME manifest or lockfile implementation.

The generic module protocol and permission model are appropriate integration boundaries. FME should not introduce Minecraft-specific RPC knowledge into Core.

## 5. Recommended target architecture

Use two complementary layers rather than moving the entire FME executable into the launcher:

### FME Base library/contracts

A small, versioned, game-neutral Rust library containing:

- Generic artifact/source identity and installation receipt types.
- Shared manifest/lock validation primitives.
- Safe path and filename validation.
- Streaming hash and integrity verification.
- File inventory and managed-file reconciliation primitives.
- Staging/transaction/rollback primitives.
- Generic dependency graph and update-policy types where their semantics are genuinely shared.

Game modules compile against the compatible FME Base version and provide their own schemas, providers, compatibility rules and installation plans.

### Core host services

Core owns cross-module host capabilities exposed through the generic, permission-checked module protocol:

- Download transport and progress/cancellation.
- Credential and secret mediation.
- Shared cache/index facilities where cross-module reuse is justified.
- Logging/diagnostic context.
- Permission-checked filesystem operations only where a clear security boundary requires host mediation.

The module remains responsible for deciding what a game-specific installation means. Core must not infer game semantics from filenames or provider IDs.

### Game modules

Each module supplies:

- Its own manifest schema and game target model.
- Provider adapters and authentication requirements.
- Compatibility and dependency policy.
- File placement and special installer logic.
- Game-specific detection, launch and configuration behaviour.
- UI and workflow orchestration.

This preserves the separate-process module architecture while avoiding duplicated low-level mod-management code.

## 6. Extraction order and gates

1. **Finish the source-level audit.** Map each candidate function to its callers, tests, dependencies and game assumptions.
2. **Define contracts before moving implementations.** Agree artifact identity, file plan, install receipt, dependency and provider interfaces.
3. **Extract deterministic primitives first.** Start with safe paths, hashing, validation helpers and generic file verification.
4. **Extract transaction primitives next.** Require tests for collisions, partial failures, rollback and symlink/path attacks.
5. **Add host services selectively.** Downloading, credentials and cache services need explicit permission, cancellation and ownership semantics.
6. **Adapt Minecraft FME without changing user-visible behaviour.** Keep a compatibility layer while its module adopts the shared contracts.
7. **Prove a second game use case.** Validate the abstractions against a different mod-management model before declaring FME Base stable.

### Required gates

- No wholesale copy of Minecraft source into Core.
- No game-specific enums or provider API payloads in generic Core contracts.
- No secrets in manifests, lockfiles or exports.
- Every managed write is staged, validated and recoverable.
- Existing Minecraft manifest/lock data remains readable or has an explicit migration.
- Core still builds and runs with zero game modules installed.
- Minecraft remains an independently built module.
- A second module can use the shared contracts without depending on Minecraft code.

## 7. Audit limitations and next work

This is a static first pass over the current source and package manifests. It does not yet include:

- Full call-graph and duplicate-implementation analysis.
- Function-by-function dependency classification.
- Filesystem transaction and rollback review.
- Test coverage mapping for every extraction candidate.
- Windows-specific filesystem behaviour review.
- Runtime or end-to-end validation.

**Next audit task:** inspect the complete install/update transaction paths in `fme_resolver.rs` and `fme_archive.rs`, trace every caller, and compare them with legacy Core implementations. Then produce a function-level extraction matrix before proposing code changes.
