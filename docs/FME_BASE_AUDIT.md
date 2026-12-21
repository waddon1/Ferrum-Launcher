# Ferrum Mod Engine Base: initial code audit

**Audit date:** 2026-12-21  
**Audited branch:** `module-repository` at `95491eb11e557cd64246adfc7216bb47d6cb369ea3b9a4dbc6088d1c47d80d5b`  
**Core comparison branch:** `Linux-Vulkan` at `5e437d4d8237727101742e89560585b5fc707881ddd0161bed3da184a229aadd`  
**Status:** Static source audit plus shared-library refactor in the Minecraft package. No FME implementation has been moved into Ferrum Core. CI validates compilation and the existing automated tests; user-facing runtime behaviour still requires hands-on testing.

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


## 8. Second-pass audit: transaction paths, callers and tests

**Scope:** Function-level static review of `fme_resolver.rs`, `fme_archive.rs`, `fme_server.rs`, `installer.rs`, `main.rs`, and the standalone `bin/fme.rs` CLI. This pass also compared the current Core module protocol and the legacy Core Packwiz implementation.

### 8.1 Function-level extraction matrix

| Current function / area | Current callers or duplicates | Reuse decision | Notes |
|---|---|---|---|
| `fme::safe_relative_path` | Manifest validation | Extract as shared path policy primitive | Current rules are suitable as a starting point; define portable Windows/Linux semantics and limits centrally |
| `fme_archive::safe_archive_path` | MRPack and CurseForge import | Merge with shared path policy, but preserve archive-specific validation | Archive entry names need stricter checks than ordinary install destinations |
| `fme_resolver::validate_filename` | Provider resolution and download | Extract safe filename validation | Keep provider-specific error context outside the primitive |
| `fme_server::safe_relative` | Server deployment | Duplicate of the same conceptual rule | Strong evidence for a shared path utility |
| `fme::sha256_hex` and `fme_server::sha_hex` | Lock generation and server deployment | Consolidate into shared streaming/in-memory hash utilities | The server helper duplicates SHA-256 formatting |
| `Lockfile::verify_files` | Module install verification, update preflight, CLI verification and server verification | Extract a generic managed-file verifier after receipt schema redesign | Current lock model is Minecraft-provider-specific |
| `download_and_lock` | Module install, module update staging and CLI install/update | Split into provider-neutral download/verify and game-aware lock/receipt creation | Current function combines HTTP, CurseForge credential handling, checksum algorithms, staging, publication and Minecraft lock construction |
| `publish_fme_reconciliation` | Module update workflow | Extract a transaction engine only after its file-plan contract is defined | Good implementation reference; it is not yet a generic transaction API |
| CLI `apply_updates` | Standalone CLI update command | Remove duplication by sharing module-level update orchestration | It independently implements backup, publish and rollback |
| `write_fme_manifest_atomic` / CLI `write_atomic` | Module and CLI manifest mutation | Consolidate atomic file-write primitive | Ensure replacement semantics are correct on Windows as well as Linux |
| MRPack/CurseForge import and export | Module and CLI wrappers | Keep format handlers in Minecraft module | Reuse only archive extraction safety and transaction primitives |
| `installer.rs` modpack instance staging | Modpack installation | Keep game workflow in Minecraft; use shared transaction primitives | It owns instance layout, `.minecraft` paths and Minecraft installation sequencing |
| `fme_server::build_fme_server` | Module server action | Keep orchestration in Minecraft module | It is NeoForge-specific; reuse verified downloads, path checks and transaction services |

### 8.2 Transaction and filesystem findings

The implementation already uses several good safety patterns:

- Downloads are staged before publication, streamed to disk, size-limited and checked against provider hashes.
- The resolver computes SHA-256 for the resulting lock even when a provider supplies SHA-1, SHA-512 or MD5.
- Existing files are not overwritten during a fresh install.
- Update reconciliation checks the previous lock and verifies the old managed files before replacing or removing them.
- Updates keep backups and attempt reverse-order rollback when publication fails.
- Archive imports reject traversal paths and symbolic-link entries, cap expanded override content and write extracted files with create-new semantics.
- New modpack instances are generally built in staging directories and published by rename only after setup succeeds.

These are useful foundations, but they are not yet a complete, shared transaction subsystem.

**Issues and risks to address before extraction:**

1. **Rollback is duplicated.** The module's `publish_fme_reconciliation` and CLI's `apply_updates` independently implement backup, replacement, obsolete-file removal and rollback. They already differ in details. A shared transaction engine should take a validated file plan and own the commit/rollback journal; it should not understand Minecraft manifests or providers.
2. **Directory cleanup is incomplete.** Resolver publication can create destination directories before a later file/lock publication fails. Rollback removes published files but does not consistently remove newly created empty directories. A transaction journal should track directories it creates and remove them safely on rollback.
3. **Staging cleanup has early-return gaps.** In `download_and_lock`, the staging directory is created before constructing the HTTP client and resolving the CurseForge credential. Failures at those steps can return before the staging directory is removed. Use a staging guard/RAII cleanup object.
4. **Manifest and file publication are not one transaction.** The module update path writes an expanded manifest before downloading and reconciling the replacement files. The previous-manifest snapshot is used to recover the old state, but the current manifest can temporarily disagree with the installed lock if resolution/download/publication fails. The eventual transaction should include manifest, lock and artifacts in one recoverable commit.
5. **Rollback errors are mostly discarded.** Several paths use `let _ = rename/remove...` while reporting only that rollback was attempted. The transaction layer should preserve both the original failure and any rollback failures, and leave a recoverable journal when restoration is incomplete.
6. **Archive destination publication has a narrow race.** Importers check that a destination is empty, remove it, then rename staging into place. Another process can change the destination between checks. Prefer atomic no-clobber publication or an equivalent platform-specific operation.
7. **Path checks are repeated and not always equivalent.** The project, archive, resolver, server and installer paths each apply their own checks. Consolidate the policy but retain context-specific limits and archive-entry rules.
8. **Filesystem checks can be subject to TOCTOU races.** `verify_files` uses symlink metadata before opening and hashing a path. In a concurrently modified tree, a path component could change between inspection and open. A hardened implementation should use directory handles/no-follow operations where supported and clearly document weaker platform fallbacks.
9. **Case-collision policy is implicit.** Some paths compare lowercased destinations while other operations use exact strings. Define a portable collision policy that accounts for case-insensitive filesystems and Unicode normalization before supporting broad cross-platform installation.
10. **Lock verification is not a complete inventory.** It proves listed files match recorded size/hash and path constraints; it does not identify all untracked files in a directory. Reconciliation must continue to remove only files explicitly owned by the previous receipt, never infer ownership from directory contents.

### 8.3 Provider and dependency boundary

The resolver's public result types look promising, but the current model is not provider-neutral enough to move unchanged:

- `ResolvedArtifact` contains a Minecraft `Provider` enum, provider project/version IDs, destination, URL, size and provider hashes.
- `Resolution` contains `minecraft_version` and `loader`, which makes the resolution object explicitly Minecraft-specific.
- Required dependency expansion is implemented separately for Modrinth and CurseForge and selects compatible versions using Minecraft version and loader.
- CurseForge credentials are obtained inside resolver code, including environment/compile-time fallback paths. Credential acquisition should eventually be delegated to Core's secret service, while the provider adapter receives a scoped credential.
- The download path contains provider-specific logic that sends a CurseForge API key only to approved CurseForge download hosts. This security policy belongs in the CurseForge adapter or a provider-authorised request policy, not in a generic downloader.

**Recommended future contracts:**

- `ArtifactSource`: stable source/provider identity, without a Minecraft enum.
- `ArtifactVersion`: source-defined version identity and metadata.
- `ResolvedFile`: validated URL/request policy, filename, expected size, provider checksums and destination proposal.
- `DependencyEdge`: required/optional/incompatible relation and source identity.
- `ResolutionPlan`: a graph of exact resolved artifacts plus opaque game-target context owned by the module.
- `InstallReceipt`: generic ownership, path, size, cryptographic digest and source provenance. A module-specific manifest remains separate.

The provider adapter should resolve a source's metadata and dependency semantics. The game module decides whether that version is compatible with its target and where the file belongs. FME Base should not know what a Minecraft loader or a New Vegas plugin is.

### 8.4 Existing module and CLI duplication

The Minecraft module executable and the standalone FME CLI both compile the same source files through separate module declarations/path attributes. They share the manifest and resolver implementations, but update orchestration is duplicated:

- Module RPC update flow validates the old installation, resolves dependencies, stages new files and calls `publish_fme_reconciliation`.
- CLI `apply_updates` performs its own provider update selection and a separate backup/publish/rollback implementation.
- The CLI has its own Modrinth and CurseForge latest-compatible version selection functions.

Before extracting FME Base into Core, the Minecraft package itself should have one internal library layer consumed by both the module executable and CLI. That removes drift between two front ends without making the CLI a Core responsibility.

### 8.5 Automated test coverage observed

| Area | Tests observed in source | Coverage assessment |
|---|---:|---|
| `fme.rs` manifest/lock model | 10 unit tests | Good baseline for schema, pinning, path rejection, round-trip and hash verification |
| `fme_resolver.rs` | 6 unit tests | Narrow: provider version preference, loader mapping, URL and filename validation; no observed end-to-end download/rollback tests |
| `fme_archive.rs` | 3 unit tests | Narrow: archive path validation, imported IDs and loader mapping; no observed full archive extraction adversarial tests |
| `installer.rs` | 1 unit test | Insufficient coverage for install/staging/cleanup behaviour |
| `main.rs` FME RPC/update paths | No unit tests observed | Critical transaction and manifest-mutation paths need extracted testable functions |
| `bin/fme.rs` update orchestration | No unit tests observed | Duplicated update path needs tests before it is consolidated |
| `fme_server.rs` | No unit tests observed | Server deployment, override collision and rollback need tests |

This is a source-level test declaration count, not a test execution result. The existing CI pass confirms the code compiled and its current automated tests passed; it does not validate untested failure paths.

### 8.6 Refined extraction sequence

1. **Unify Minecraft package internals first.** Add a module library consumed by both the module process and `fme` CLI. Move shared FME orchestration out of the two front ends; preserve current CLI and RPC behaviour.
2. **Create a tested filesystem safety layer.** Consolidate relative-path, filename, archive-entry and collision rules, with platform-specific tests.
3. **Create a generic integrity/receipt layer.** Standardise streaming hashes, provider checksum verification, file receipts and installed-file verification. Keep the current Minecraft lockfile as a compatibility adapter.
4. **Build the transaction engine.** Add a validated file plan, staging guard, journal, atomic publication, rollback reporting and crash recovery. Test simulated failures at every commit step.
5. **Separate provider adapters from download transport.** Move HTTP transport/progress/cancellation behind a shared service or stable interface; keep Modrinth and CurseForge semantics in Minecraft initially.
6. **Only then move proven, game-neutral contracts and primitives into Core FME Base.** Core host services should be exposed through explicit, permission-checked protocol capabilities, not by importing module implementation code.
7. **Prove the abstractions with a second game design.** Use New Vegas or Mass Effect requirements to test whether the contracts are truly generic before freezing their public API.

**Decision after second pass:** The best first extraction is not the provider resolver or archive system. It is the lower-level **filesystem safety + integrity + transaction foundation**, preceded by removing the module/CLI duplication. Provider abstraction should follow after the generic artifact and game-target boundaries have been proven.

## 9. Implementation update: shared Minecraft FME library

The first step of the extraction sequence has now been implemented on
`module-repository`:

- Added `modules/minecraft/src/lib.rs`, exposing the shared package library
  `ferrum_minecraft_module`.
- Exported `fme`, `fme_resolver`, `fme_archive` and `mrpack` from that library.
- Updated `src/main.rs` (the hosted module process) to consume the library.
- Updated `src/bin/fme.rs` (the standalone CLI) to consume the same library.

This removes the separate source-module declarations/path attributes for those
shared FME components. The two front ends now compile against the same module
implementations. The refactor does **not** move FME into Ferrum Core and does
not yet consolidate update/install orchestration, which remains a separate
follow-up task.

Relevant commits:

- `aa49bce` — introduce the shared FME library.
- `03e7c8f` — migrate the hosted module process to it.
- `534ca5e` — migrate the standalone CLI to it.

The CI workflow completed successfully for commit `542db5c` (run
`50838219761`). The run passed the module/FME/CLI test step, built every
Minecraft module binary, and uploaded the Linux binaries. This verifies the
shared-library refactor at the CI level; it does not validate untested runtime
failure paths.

## 10. Provider architecture clarification: CurseForge and other catalogues

CurseForge should be treated as a potentially cross-game provider, not as a Minecraft-only capability. Its usefulness for a game depends on the catalogue actually containing that game's content and on the available API metadata and download terms; a provider adapter must not assume every game has equivalent project, version, dependency or compatibility fields.

The future FME Base should define an optional provider-adapter boundary rather than embed CurseForge or any other catalogue client as a mandatory Core dependency:

- **FME Base:** provider-neutral source/artifact identity, version references, metadata normalization, download hand-off, integrity verification and common error/progress contracts.
- **Provider adapters:** CurseForge, Nexus Mods, Modrinth and future sources implement the common boundary where supported. Authentication, API quotas, host allow-lists and provider-specific response parsing remain adapter concerns, with secrets mediated by Core services.
- **Game modules:** declare which providers they support and translate provider metadata into game-specific compatibility, dependency, destination and installation rules.

CurseForge's Minecraft project/file identifiers and Minecraft loader/version compatibility must remain in the Minecraft adapter. A future non-Minecraft module may reuse the CurseForge transport/catalogue adapter only if the relevant game is represented in the catalogue; otherwise it should use another adapter such as Nexus Mods. Provider availability must be capability-discovered or explicitly declared per module, not assumed globally.

This clarification does not change the immediate extraction sequence: first unify and test Minecraft FME orchestration, then extract generic filesystem safety, integrity and transaction primitives. Provider contracts and adapters follow once a second-game use case has been mapped well enough to avoid freezing a Minecraft-shaped API.


## 11. Scope reset: finish the Minecraft module before designing Core FME Base

The shared-library refactor is complete and CI-verified. The next phase is
deliberately narrower than the original extraction sequence.

**Immediate priorities:**

1. Keep all FME implementation inside the Minecraft package.
2. Prioritise working Minecraft modpack and mod workflows over generic
   cross-game abstractions.
3. Add tests around existing install, update, import and rollback behaviour
   where gaps affect real workflows.
4. Fix concrete reliability or user-facing defects as they are found.
5. Revisit extraction only when a second game module is actively being designed
   and its requirements can be compared against Minecraft.

**Deferred:**

- No FME Base implementation in Ferrum Core yet.
- No generic provider framework redesign.
- No standalone transaction-engine project.
- No wholesale rewrite of the resolver, archive handlers or lockfile.
- No consolidation of the two update paths until their behavioural differences
  are understood and a small shared operation can be isolated without changing
  working behaviour.

The module and CLI do contain separate update publication paths. They overlap
in backup, replacement and rollback, but they are not identical: the hosted
module reconciles a previous lock against a new lock (including obsolete
managed files and a previous-manifest snapshot), while the CLI applies its own
resolved update set and staging layout. Treating them as identical and merging
them immediately would risk changing semantics. First cover both paths with
focused tests; share only the parts that are demonstrably common.

**Next practical gate:** select one complete Minecraft FME workflow (install,
update, import or export), trace its UI/RPC/CLI path, and test its success and
failure cases. Do not start another architectural extraction task until that
workflow is reliable.
