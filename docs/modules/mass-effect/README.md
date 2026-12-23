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
- Ferrum Core remains responsible for the launcher, UI, security, module management and shared application services. Cross-game provider integrations—especially Nexus Mods account connectivity, search, metadata/file discovery and download handling—belong in Core so every supported game can reuse one implementation.
- The Mass Effect module owns Mass Effect / LMP detection, compatibility, file layouts, game-specific mod rules, installation destinations, LMP update operations, repair and launch integration.
- A shared Core Nexus service must not contain Mass Effect- or Fallout-specific installation logic. Modules declare their Nexus game identifier and supported capabilities, then consume the shared provider service.
- Keep FME focused on provider-neutral mod/archive installation primitives and reusable mod-management workflows. It should consume shared provider services rather than maintain a separate Nexus client per game; Core remains the owner of the shared Nexus connection, API, search and download integration.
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


## 4. Manual-first downloads and archive importing

**Manual acquisition is the first implementation milestone. Do not make the initial Mass Effect module or its first usable release dependent on Nexus Mods application approval.** Public Nexus application registration may take time, so manual browser downloads and local archive imports must be implemented and tested first.

### Manual LMP installation

- Let users open the official LMP distribution page in their browser and download the required LMP package and Launcher Mod themselves.
- Let users select the downloaded files from disk and import them into Ferrum without a Nexus account, API key or connected provider.
- Support the documented package/archive formats actually used by the current official release; confirm formats during implementation rather than assuming every file is a ZIP.
- Validate package identity, expected contents, version and trusted hashes where available before installation. A filename or successful extraction is not proof of authenticity.
- Explain missing, unsupported, corrupt or mismatched files and allow the user to retry with another download.
- Keep downloaded source archives separate from the managed installation and preserve them only according to an explicit storage policy.
- Never scrape Nexus pages, extract browser cookies or bypass account, download or file-access restrictions. The user performs the download through the normal browser flow.

### Individual mod downloads and imports

The initial manual workflow must also cover individual Mass Effect mods, not only the LMP installer:

- Users can download an individual mod through its normal browser download page and import the resulting local archive into Ferrum.
- Provide an import flow that identifies the archive, inspects its contents and presents the proposed installation actions before writing to the game or mod-managed directories.
- Validate supported archive formats, path safety, file collisions, required dependencies and game/LE3 compatibility where metadata is available.
- Preserve source archives and record installed mod identity, version, source information and file ownership so Ferrum can verify, update or remove managed files safely.
- Do not assume every Mass Effect mod is compatible with LMP. Clearly distinguish LMP-compatible mods from single-player-only or unverified packages.
- Require explicit confirmation before installation, replacement, update or removal. Never overwrite user files silently.
- Start with reliable local archive import and installation; broad in-app Nexus search and one-click provider downloads can follow later.

### Separate initial installation from LMP updates

- Treat the initial full LMP package and Launcher Mod downloads as a Nexus/provider distribution workflow.
- Treat LMP version-to-version updates as a separate workflow driven by the authoritative LMP update service and its manifests/delta bundles.
- Do not assume Nexus supplies LMP's incremental update metadata or delta payloads.
- Keep the initial package source configurable so an authorised mirror or alternative official source can be supported without redesigning the installer.
- Verify downloaded packages against trusted release metadata and hashes before installation.

### Nexus mod discovery with manual download handoff

The Mass Effect module should expose the shared Ferrum Core Nexus discovery service, separate from Nexus file downloading. This is a cross-game Core capability, not a Mass Effect-only integration:

- Let users search/browse Mass Effect Legendary Edition mods from within the module when authorised Nexus metadata access is available.
- Show available metadata such as mod title, thumbnail, author, summary, version/update information and Nexus mod page.
- Selecting a result opens that mod's official Nexus page in the user's browser. The user downloads the archive there and imports it through Ferrum's manual archive importer.
- Do not trigger API file downloads from a result in this manual-first workflow.
- Keep discovery and archive import provider-neutral enough that the same local import flow works for files obtained from other legitimate sources.

**Approval constraint:** Do not assume live in-app Nexus search is available before Ferrum has the required Nexus application registration/API credentials. Nexus API documentation says API requests identify the user and application, and an application must be registered to receive its app ID. Do not scrape Nexus HTML, use undocumented/private search endpoints, or rely on browser cookies to manufacture an in-app catalogue. Until authorised metadata access is available, provide a clearly labelled **Search Nexus in Browser** action that opens the official Mass Effect Legendary Edition Nexus search/browse page. Live in-module result cards can be enabled once Nexus authorises Ferrum's metadata access.

This preserves the desired workflow: browse/search Nexus, open the mod page, download manually, then import and install in Ferrum—without waiting for API download integration.

### Later milestone: shared Core Nexus service and application registration

The Nexus connector is a shared Ferrum Core service intended for reuse by multiple game modules, including Mass Effect Legendary Edition and Fallout: New Vegas. Implement the manual download/import workflow first; public Nexus application registration and authenticated API integration must not block initial LMP installation or individual mod archive importing.

For a public Ferrum release, do not ship a developer's personal API key or ask every user to paste a personal key as the permanent integration design.

Nexus's published API guidance describes this flow:

1. During development, use a personal API key only for testing/personal use as allowed by Nexus policy.
2. Submit a test build and intended API usage to Nexus Mods support for public application registration.
3. Provide the requested application name, description and logo; Nexus issues an application slug for SSO.
4. Ferrum opens a WebSocket connection to `wss://sso.nexusmods.com`, sends a generated unique session ID and the registered application slug, and keeps the connection alive with periodic pings.
5. Ferrum opens the corresponding Nexus SSO page in the user's browser. The user signs in if needed and explicitly authorises Ferrum.
6. Nexus returns an application-specific API key through the WebSocket. Ferrum stores it securely and closes the SSO session.

The user therefore should expect to log in to their own Nexus account and authorise Ferrum once, then reconnect only if the key is revoked or otherwise invalid. Nexus users can revoke the application's key from their account. SSO is optional for registered applications, but Nexus describes it as the most convenient way to provide the key. A manual application-specific key entry can be a development or fallback path if policy permits; never use a shared key belonging to the developer or another user.

### API use and download entitlement

- Use the current Nexus API and its documented endpoints; do not use the retired legacy API, scrape website pages, replay private browser requests, or extract/reuse browser cookies.
- Nexus identifies its REST v3 API as the actively developed API, but the current Vortex OpenAPI schema marks the file-download-link endpoint as **Experimental**. Keep this integration isolated behind the FME Nexus adapter and expect API changes; verify endpoint status and terms with Nexus before release.
- Public mod/file metadata may be retrievable without a user credential on supported endpoints. User-specific functions and API access require the appropriate credential.
- The documented v3 download-link endpoint issues signed CDN URLs. Its current schema says Premium users, files with direct download enabled, and official files are eligible without the free-user website key; other free users must supply the `key` and `expires` values generated by the Nexus website. The signed links expire after four hours.
- Therefore, **do not assume Premium is required for LMP**, and do not assume a free account can always use a direct API download. The actual LMP file flags/eligibility and whether its files are classed as official must be confirmed. If a free user needs the website-generated key/expiry pair, use a supported user-mediated website flow rather than attempting to invent or bypass those values.
- A Nexus account/API authorisation and Premium download entitlement are different things. Ferrum must explain the exact restriction returned by Nexus instead of presenting Premium as mandatory without evidence.
- If API download is unavailable for a user, offer an official browser/manual download path and allow the user to import the downloaded archive into Ferrum, then validate it before installation.

### Credentials, download security and error handling

- Request only the API access needed for LMP package discovery and download.
- Store user API keys/tokens using Ferrum's secure credential facilities; never write secrets to logs, module settings in plaintext, crash reports or exported installation metadata.
- Include accurate `Application-Name` and `Application-Version` headers as requested by Nexus.
- Respect Nexus API quotas and rate limits; handle HTTP 401, 403, 410, 429 and transient CDN/network errors distinctly.
- Treat signed CDN links as short-lived secrets. Do not persist them as durable download references or expose them in logs.
- Support resumable downloads only where the CDN and response headers safely support byte ranges; otherwise restart cleanly.
- Verify final archive size and cryptographic hashes where trusted hashes are available. Do not treat a successful HTTP response as proof that the package is valid.
- Never bypass account restrictions, Premium gates, file moderation/quarantine, or Nexus access controls.

### Shared Core provider boundary and FME responsibilities

- Ferrum Core owns the shared Nexus integration: account connection/SSO, secure credential lifecycle, API client, search and browse, mod metadata, file listings, download-link requests, download transport, caching, rate limits and provider error handling.
- Core exposes a stable, permission-controlled provider service to modules. A module declares its Nexus game domain and capabilities; Core must not hardcode game-specific installation behaviour.
- Game modules own game-specific compatibility, mod types, dependencies, package interpretation, destination paths, conflict rules and installation/removal procedures.
- FME supplies provider-neutral archive inspection, staging and mod-management primitives where appropriate. It should not duplicate Nexus authentication, search or API clients in each game module.
- Manual browser downloads and local archive imports remain first-class and work without a Nexus account or API approval. The shared Nexus service augments rather than replaces that path.
- Initial Nexus functionality can be delivered in stages: first the authorised shared discovery/search service with links to Nexus pages; later authenticated file discovery and direct downloads when the public application is approved.

The same Core Nexus service should be reusable by Mass Effect, Fallout: New Vegas and future supported modules. Each module contributes its own game identifier and installation rules; it does not implement its own Nexus connector.

### Primary references

- [Nexus Mods API Acceptable Use Policy](https://help.nexusmods.com/article/114-api-terms-of-use) — public application registration, testing with personal keys, SSO and credential handling expectations.
- [Nexus Mods API client documentation](https://github.com/Nexus-Mods/node-nexus-api/blob/master/docs/README.md) — API-key model and WebSocket SSO sequence.
- [Nexus Mods Vortex API v3 OpenAPI schema](https://github.com/Nexus-Mods/Vortex/blob/master/packages/nexus-api-v3/schema/openapi.yaml) — current mod-file download-link endpoint and free/Premium eligibility rules.
- [Official LMP Nexus listing](https://www.nexusmods.com/masseffectlegendaryedition/mods/2009) — current package and Launcher Mod installation instructions.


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
| Manual archive importer | Import local LMP packages, Launcher Mod files and individual mod archives; inspect, validate and stage proposed changes. |
| Mod installation manager | Track mod identity, version, compatibility, dependencies and owned files; install, verify and remove only managed files. |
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
- Before importing a package or mod, show detected identity/version, compatibility, required dependencies, target paths and proposed file changes.
- Before an update or repair, show the target version, source version, download size, required disk space and categories of file changes.
- Require confirmation before applying update, repair, removal or other destructive file operations.
- Display progress for discovery, download, verification, reconstruction, staging and deployment.
- Allow safe cancellation during downloads and reconstruction.
- Distinguish a resumable download from an installation that has been modified.
- Never imply that an update succeeded until final validation and deployment have succeeded.

## 8. Testing requirements and acceptance criteria

### Manual downloads and mod imports

- Complete LMP installation using browser-downloaded local files without Nexus authentication.
- Import and validate the LMP package and Launcher Mod as separate required inputs where the current release requires them.
- Import supported individual mod archives without a connected provider account.
- Reject unsafe paths, malformed archives, unsupported formats and incompatible packages without modifying the live installation.
- Show a reviewable file-change plan and require approval before applying it.
- Track managed file ownership so removal does not delete unrelated user files.
- Distinguish LMP-compatible mods from single-player-only and unverified mods.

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
2. When Mass Effect work begins, audit the Ferrum module SDK and existing module contracts.
3. Confirm LMP's authoritative release metadata, manifest formats, package tooling and Linux runtime requirements.
4. Implement discovery, validation and read-only adoption.
5. Implement manual browser-download import for the official LMP package and Launcher Mod; do not wait for Nexus application approval.
6. Implement individual mod archive importing, compatibility checks, dependency reporting, safe installation and managed-file tracking.
7. Implement a reliable full LMP installation baseline and verify it on Linux.
8. Implement the delta manifest parser, downloader and each operation type.
9. Implement staged application, integrity verification, repair and rollback.
10. Implement launch integration and test real installations and update chains on Linux.
11. Build Nexus support as a shared Ferrum Core service for all supported games. First pursue the authorised in-app discovery/search capability; add authenticated file discovery and direct downloads after public application approval. Keep manual browser downloads and archive imports fully usable throughout. FME provides provider-neutral archive/mod-management primitives, while game modules supply game-specific installation rules.
12. Move the module and its documentation into the planned standalone Ferrum modules repository when the Minecraft module is complete.

**Priority rule:** Minecraft Modrinth installation and playing must be fully functional first. This branch is for preserving the Mass Effect design and requirements in the meantime; it does not authorize diverting current Minecraft implementation effort.
