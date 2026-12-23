# Mass Effect Legendary Edition Module — Planning Specification

**Status:** Planning only  
**Working branch:** `feature/mass-effect-module-planning`  
**Current repository:** `waddon1/Ferrum-Launcher`  
**Intended destination:** A future standalone Ferrum modules repository (planned as `Ferrum-Modules`) after the Minecraft module is complete.

This document records the agreed scope and technical requirements for a native Rust Ferrum module focused initially on **Mass Effect Legendary Edition Multiplayer (LMP)** on Linux. It is a planning specification, not an implementation or a commitment that any workflow has already been tested.

## 1. Project goals and boundaries

### Initial goal

Build a native Linux/Rust replacement for the LMP installation and management workflows users currently rely on ME3Tweaks Mod Manager for. The first milestone is reliable LMP installation, adoption of existing installations, updating, validation, repair and launch integration.

The initial priority is LMP. Do not expand the first milestone into a general-purpose Mass Effect single-player mod manager or attempt to reproduce every ME3Tweaks feature.

### Ferrum architecture

- Game-specific functionality belongs in independently versioned Ferrum modules, not Ferrum Core.
- Ferrum Core remains responsible for the launcher, UI, security, module management and shared application services.
- The Mass Effect module owns Mass Effect / LMP detection, compatibility, file layouts, installation, update operations, repair and launch integration.
- Implement natively in Rust for Linux. Do not make the module depend on running ME3Tweaks or its Windows application through Wine.
- Keep the module separable so it can be moved into the planned `Ferrum-Modules` repository when the Minecraft module is complete.
- Do not couple this work to Minecraft module internals or change the Minecraft release workflow.

## 2. Required feature: discover and adopt existing LMP installations

Ferrum must be able to detect an LMP installation created before the Ferrum Mass Effect module existed. Users must not have to redownload the large multiplayer installation merely to begin managing it with Ferrum.

### Discovery

1. Detect supported Mass Effect Legendary Edition / LE3 installations using known platform locations and installation metadata.
2. Detect LMP installations in their dedicated installation location, separately from an ordinary modded LE3 game directory.
3. Offer manual directory selection when automatic discovery does not find the installation.
4. Do not assume a path, installation layout or version based solely on a directory name.

### Identification and validation

- Inspect expected LMP directory structure, required files and version metadata.
- Build a local file inventory containing normalized relative paths, file sizes and SHA-256 hashes.
- Verify the installation against authoritative LMP release/update metadata wherever available.
- Establish the actual installed version and whether it is a supported source version for an available delta.
- Distinguish a valid installation from an incomplete, modified, corrupted or unsupported one.
- Do not silently classify an arbitrary LE3 modded directory as LMP.

### Adoption workflow

Adoption must initially be read-only. Before the user confirms adoption, Ferrum must not modify, delete, move or replace any files in the discovered installation.

After explicit confirmation:

- Register the existing directory as a Ferrum-managed LMP installation in place.
- Preserve its existing files; do not copy multiple gigabytes into a new Ferrum directory.
- Save Ferrum's own installation metadata and inventory separately from the game files.
- Make the adopted installation available to the same update, verify, repair, launch and uninstall-management workflows as an installation created by Ferrum.
- Clearly show the detected version, validation result and any limitations before adoption.

### Adoption outcomes

| Result | Meaning | Expected action |
|---|---|---|
| Compatible | Recognized, complete installation at a supported version | Offer adoption without a full download |
| Needs repair | Recognized LMP installation with missing, modified or corrupt files | Offer a repair plan; require approval before changing files |
| Unsupported | Incomplete, incompatible or unrecognized installation, or no applicable update path | Explain why; offer a supported full installation where possible |

A local inventory is not proof of authenticity by itself. Version claims and update eligibility must be checked against trusted release metadata and the expected source-file hashes.

## 3. Required feature: incremental LMP updates

**Incremental updating is a mandatory architectural requirement, not a later optimization.** LMP is large; downloading the complete installation for every release is unacceptable when a compatible delta is available.

The design should be informed by ME3Tweaks' LMP delta updater and Project Milan's delta-bundling format. Ferrum should implement a native Rust solution and preserve format compatibility only where that is practical, documented and legally appropriate.

### Update discovery and delta selection

- Query the authoritative LMP update service for the latest stable release and available update paths.
- Read the installed version and determine whether an offered delta's exact source version matches it.
- Select a delta only when its source version, destination version and format are supported.
- Support a full-release fallback when no compatible delta exists, the source installation fails validation, or the update format is unsupported.
- Present the target version, changelog, download size, installed source version and proposed operation before applying an update.
- Applying an update requires an explicit user action. Never silently update LMP.

### File-level operations

The update engine must support the operation types used by the ME3Tweaks / Project Milan LMP update format:

| Operation | Required behaviour |
|---|---|
| `write` | Create a new file from downloaded payload bytes. |
| `copy` | Reuse bytes from a verified file in the existing installation. |
| `rawdelta` | Apply a binary JPatch-style delta to an existing source file. |
| `pkgdelta` | Decompress a Mass Effect package, apply a delta to its decompressed data, validate and recompress it. |
| `tfcbuild` | Reconstruct a texture cache file from ranges in existing TFC files and new payload data. |

The operation engine must validate every source path, source file and payload before relying on it. Unknown operation types or unsupported format versions must fail safely before modifying the installation.

### Download behaviour

- Support chunked downloads (ME3Tweaks documents chunks up to 500 MiB).
- Verify each chunk using SHA-256 before accepting it.
- Resume interrupted downloads by reusing only chunks whose size and hash match the manifest.
- Use HTTPS and validate remote URLs against an explicit policy.
- Verify the assembled archive and bundle before extracting or applying it.
- Enforce disk-space checks and report required space before beginning.
- Support cancellation without damaging the installed version.

### Integrity and path safety

- Validate the update manifest schema and supported format version.
- Verify source file size and SHA-256 against the expected source inventory before applying operations.
- Verify every downloaded payload and range table.
- Verify each reconstructed output file against the final file inventory.
- Reject absolute paths, parent-directory traversal, path collisions and paths that escape the managed installation root.
- Treat remote manifests and archives as untrusted input.
- Fail closed on unknown operations, malformed ranges, missing source files, hash mismatches or unsupported package formats.

### Staging, atomic application and rollback

Incremental downloading and atomic application are separate requirements; Ferrum needs both.

1. Build the complete updated result in a staging area without altering the live installation.
2. Validate the staged files and final inventory.
3. Preserve the existing working installation until the staged result is ready.
4. Replace the live installation using a carefully designed same-filesystem swap/rename strategy where possible.
5. Retain sufficient recovery information to restore the previous installation if deployment fails.
6. Clean up staging and temporary downloads safely after success, or preserve resumable verified download chunks when useful.

Do not claim an update is atomic unless failure testing demonstrates that the old installation remains usable after failures at each deployment stage. Filesystem semantics and cross-device moves must be handled explicitly.


## 4. Initial LMP distribution and Nexus Mods authentication

Nexus Mods integration may be required in the first usable release if the official full LMP installer/package is distributed through Nexus Mods. This is a conditional requirement: confirm the current official LMP download location, supported download method, and any redistribution or API restrictions before committing the implementation to Nexus as the only source.

### Separate initial installation from LMP updates

- Treat the initial full LMP package download as a distribution/provider workflow.
- Treat LMP version-to-version updates as a separate workflow driven by the authoritative LMP update service and its manifests/delta bundles.
- Do not assume Nexus Mods provides the incremental update metadata or delta payloads.
- Keep the initial package source configurable so an official mirror or alternative authorised source can be supported without redesigning the installer.
- Verify the downloaded full package against trusted release metadata and hashes before installation.

### User authentication and permissions

Plan for the user to authenticate their own Nexus Mods account if the selected official download route requires authenticated access or Nexus API access. Do not embed a developer's personal API key or shared account credentials in Ferrum.

The implementation must first verify the current Nexus Mods API and download requirements. In particular, establish whether the supported flow requires a user-generated API key, an OAuth-style account authorisation flow, browser-based login, or another official mechanism; do not assume these mechanisms are interchangeable.

- Provide an explicit connect/disconnect account flow if authentication is required.
- Store credentials/tokens using Ferrum's secure credential facilities; never write secrets to logs, module settings in plaintext, crash reports or exported installation metadata.
- Request only the permissions/scopes needed for the required download workflow.
- Explain when the user is being sent to Nexus Mods for authentication and return control safely to Ferrum.
- Handle expired/revoked credentials, rate limits, API errors, download restrictions and account entitlement requirements without corrupting an installation.
- Do not silently fall back to scraping private endpoints, reusing browser cookies, or bypassing Nexus Mods access controls.
- If the official route permits unauthenticated/manual downloads for some users, consider that as a supported fallback, but preserve integrity verification and clearly explain any manual step.
- Make clear that having a Nexus account, having API access, and having a Nexus Premium subscription may be distinct requirements. Confirm which, if any, are actually needed for the official LMP package before presenting them as mandatory.

### FME provider boundary

Use FME's provider-neutral adapter architecture for Nexus Mods access. The Mass Effect module should declare that it supports the Nexus provider and define the LMP-specific package identity, compatibility checks, destination and installation rules. FME should own the generic provider interaction and credential mediation; the Mass Effect module must retain control of game-specific validation and installation.

Nexus integration should initially cover only what is needed to obtain the official LMP full installer/package. Broader Nexus mod search, individual mod installation and general Mass Effect mod management remain later expansion work unless they are independently required for LMP.


## 5. Versioning, manifests and local state

- Use versioned JSON for portable update manifests, file inventories, lock/verification metadata and import/export interchange.
- Validate schemas and reject unsupported major formats safely.
- Keep internal indexes, caches, update tracking and operation history in the appropriate Ferrum module storage layer; do not make portable manifests depend on an internal database.
- Record the installed LMP version, module version, installation root, manifest/format version, file inventory and last successful validation.
- Keep user configuration separate from downloaded payloads and generated staging data.
- Never infer that an installation is pristine merely because its stored local metadata says it is.

## 6. Suggested Rust component boundaries

These are conceptual boundaries; exact crate/module names can be decided during implementation.

| Component | Responsibility |
|---|---|
| Installation discovery | Locate LE3 and LMP installations; support manual selection. |
| Installation validator | Identify LMP, verify version, paths, files and hashes. |
| Adoption manager | Register an existing installation in place, read-only until confirmation. |
| Remote update client | Fetch and validate release metadata, changelogs and delta availability. |
| Delta planner | Select a valid source-to-target update and produce a reviewable operation plan. |
| Delta downloader | HTTPS, chunking, resumable downloads, mirrors and SHA-256 verification. |
| Delta engine | Implement `write`, `copy`, `rawdelta`, `pkgdelta` and `tfcbuild`. |
| Update validator | Verify source files, payloads, reconstructed outputs and final inventory. |
| Staging / deployment manager | Stage changes, safely swap installations and roll back failures. |
| Repair manager | Compare the installed inventory with authoritative expected files and propose repairs. |
| Launch integration | Launch the adopted or Ferrum-installed LMP instance through supported Linux game/runtime arrangements. |

Keep these services testable independently of the UI. The UI should display plans and results, not contain file patching logic.

## 7. User experience requirements

- Show detected Mass Effect and LMP installations with their paths and detected versions.
- Make adoption a clear, explicit action.
- Explain validation failures in actionable language.
- Before an update or repair, show the target version, source version, download size, required disk space and categories of file changes.
- Require confirmation before applying update, repair, removal or other destructive file operations.
- Display progress for discovery, download, verification, reconstruction, staging and deployment.
- Allow safe cancellation during downloads and reconstruction.
- Distinguish a resumable download from an installation that has been modified.
- Never imply that an update succeeded until final validation and deployment have succeeded.

## 8. Testing requirements and acceptance criteria

### Discovery and adoption

- Detect supported LMP layouts in known locations.
- Support manual path selection.
- Correctly distinguish LMP from ordinary LE3 installations.
- Adopt a valid pre-existing installation without downloading or copying the full mod.
- Confirm adoption's initial scan does not modify any existing file.
- Reject or clearly classify incomplete, corrupted, modified and unsupported installations.
- Preserve the installation after cancelling adoption.

### Incremental updates

- Apply a valid delta from its exact supported source version.
- Demonstrate that unchanged files are reused rather than downloaded again.
- Test all five operation types, including package and TFC reconstruction.
- Reject a delta when source version or source hashes do not match.
- Reject corrupted chunks, archives, manifests and payloads.
- Resume a download using only verified chunks.
- Fall back to a full release when no compatible delta exists.
- Verify final output hashes and file inventory.

### Failure and recovery

- Inject failures during download, payload verification, reconstruction, staging and deployment.
- Confirm the previous installation remains usable after a failed update.
- Test cancellation and process interruption.
- Test insufficient disk space, permission errors and filesystem edge cases.
- Confirm cleanup does not delete user files or files outside the managed LMP root.

### End-to-end acceptance

The first usable release is not complete until a Linux user can:

1. Detect or manually select an existing LE3 installation.
2. Install LMP or adopt a pre-existing LMP installation.
3. Verify and manage that installation without a forced full redownload.
4. Discover an update and see whether a compatible delta exists.
5. Review and explicitly approve the update.
6. Download only the required delta payloads when a compatible delta is available.
7. Apply and validate the update with recovery of the prior version if anything fails.
8. Launch LMP successfully and verify the actual game reaches a usable multiplayer state.

CI tests alone do not prove Linux gameplay compatibility. End-to-end testing on the target Linux environment is required.

## 9. ME3Tweaks / Project Milan source study

The implementation study was performed against the `Milan` branch of the public ME3Tweaks Mod Manager repository. These files are the primary references for the LMP delta architecture:

- [LMPUpdater.cs](https://github.com/ME3Tweaks/ME3TweaksModManager/blob/Milan/MassEffectModManagerCore/modmanager/milan/updater/LMPUpdater.cs) — update application, reconstruction and deployment.
- [LMPUpdateManifest.cs](https://github.com/ME3Tweaks/ME3TweaksModManager/blob/Milan/MassEffectModManagerCore/modmanager/milan/updater/LMPUpdateManifest.cs) — manifest schema and the five operations.
- [LMPUpdateDownloader.cs](https://github.com/ME3Tweaks/ME3TweaksModManager/blob/Milan/MassEffectModManagerCore/modmanager/milan/updater/LMPUpdateDownloader.cs) — chunked/resumable download and hash verification.
- [LMPUpdateBundle.cs](https://github.com/ME3Tweaks/ME3TweaksModManager/blob/Milan/MassEffectModManagerCore/modmanager/milan/updater/LMPUpdateBundle.cs) — bundle header, manifest binding, payload verification, path safety and hashing helpers.
- [LMPUpdateData.cs](https://github.com/ME3Tweaks/ME3TweaksModManager/blob/Milan/MassEffectModManagerCore/modmanager/milan/updater/LMPUpdateData.cs) — package recompression and TFC range reconstruction.
- [LMPOnlineUpdate.cs](https://github.com/ME3Tweaks/ME3TweaksModManager/blob/Milan/MassEffectModManagerCore/modmanager/milan/updater/LMPOnlineUpdate.cs) — remote update manifest, version matching and delta selection.

The source comments state that the LMP manifest format is ported from Project Milan's `MilanDeltaBundler`. The Rust implementation should study the format and behaviour carefully, but must not blindly copy code.

### Licensing

ME3Tweaks Mod Manager is GPL-3.0 licensed. Treat its implementation as a reference for research. Before copying, translating or adapting any implementation code or substantial protectable expression, review the applicable licence obligations and compatibility with Ferrum's intended licensing. Prefer an independently written Rust implementation based on documented formats and observable behaviour, with provenance recorded for any reused code.

## 10. Work sequence

1. Complete and validate the Minecraft Modrinth installation and actual gameplay workflow first.
2. When the Mass Effect work is resumed, audit the Ferrum module SDK and existing module contracts.
3. Confirm LMP's authoritative release metadata, manifest formats, package tooling and Linux runtime requirements.
4. Implement discovery, validation and read-only adoption.
5. Implement full LMP installation as a reliable baseline.
6. Implement the delta manifest parser, downloader and each operation type.
7. Implement staged application, integrity verification and rollback.
8. Implement repair and launch integration.
9. Test with real existing installations and real LMP update chains on Linux.
10. Move the completed module and its documentation into the planned standalone Ferrum modules repository when the Minecraft module is complete.

**Priority rule:** Minecraft Modrinth installation and playing must be fully functional first. This branch is for preserving the Mass Effect design and requirements in the meantime; it does not authorize diverting current Minecraft implementation effort.
