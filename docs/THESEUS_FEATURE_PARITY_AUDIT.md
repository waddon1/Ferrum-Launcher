# Theseus Launcher Feature-Parity Audit

Audit target: `theseus-launcher-integration` app branch and `theseus-runtime-integration` Minecraft module branch, as inspected on 2026-12-22.

This document distinguishes functionality already present in the legacy launcher, functionality integrated into the Theseus path, and genuinely missing migration work. It is intended to prevent duplicate implementation and repeated roadmap work.

## 1. Installed modpack library

| Capability | Legacy launcher | Theseus path | Remaining work |
|---|---|---|---|
| List installed modpacks | Present | Present; linked modpacks filtered from Theseus instance list | Verify with real installs |
| Featured-style pack cards | Present | Present | Visual parity review after functional validation |
| Show pack version, Minecraft version and loader | Present | Present | Verify actual metadata |
| Play | Present | Present; launches through Theseus | Real gameplay test |
| Manage mods | Present | Present; opens Theseus mod manager | Add Mods tab and preview/approval flow |
| Per-instance Java and memory settings | Present | Not wired to Theseus Library | Implement Theseus settings integration; do not route Theseus packs through legacy metadata |
| Open instance folder | Present | Not wired to Theseus Library | Add safe path lookup/open action |
| Rename | Present | Not wired to Theseus Library | Add Theseus-backed rename action |
| Duplicate | Present | Not wired to Theseus Library | Add Theseus-backed duplicate action |
| Delete | Present | Not wired to Theseus Library | Add confirmed Theseus-backed delete action |
| Resource packs and shaders | Present in legacy manager | Not audited as migrated | Decide whether Theseus content APIs support the same workflows before implementation |

The Library intentionally excludes ordinary vanilla/custom profiles. Do not restore vanilla instance creation to this page.

## 2. Mod management

| Capability | Legacy launcher | Theseus path | Remaining work |
|---|---|---|---|
| Installed mod inventory | Present | Present through Theseus indexed content inventory | Verify on a real installed pack |
| Filter installed mods | Present | Present | None identified |
| Enable/disable | Present | Present; respects locked content | Verify persistence and pack locks |
| Remove user-added mods | Present | Present; respects locked content and requires confirmation | Verify on a real pack |
| Add Mods search | Present; searches Modrinth by Minecraft version and loader | Missing from Theseus window | Migrate search UI and use Theseus APIs |
| Select compatible version | Present; selects a compatible release or fallback | Backend integration not yet wired | Select a compatible version before preview |
| Resolve dependencies | Legacy resolver exists | Theseus preview and install APIs exist | Wire preview into GUI; do not reimplement resolver |
| Review dependencies before install | Legacy flow installs via its own resolver | Missing from Theseus UI | Display primary project, dependencies and skipped/conflicting items |
| Explicit install approval | Legacy Add action starts install | Missing from Theseus UI | Only call install after user confirms the preview |
| Individual mod update checks | Legacy behaviour must remain separate | Must not run automatically | Manual check only, or within user-approved pack update |

Important implementation references:
- Legacy Add Mods window: `src/gui/windows.rs::mods_window`.
- Theseus mod manager: `src/gui/windows.rs::theseus_mods_window`.
- Existing Theseus preview wrapper: `src/module_system/minecraft_client.rs::preview_theseus_mod_install`.
- Existing Theseus install wrapper: `src/module_system/minecraft_client.rs::install_theseus_mod`.
- Module RPCs: `minecraft.theseus.instances.content.preview_install` and `minecraft.theseus.instances.content.install`.
- The preview RPC calls the non-mutating dependency resolver. The install RPC is a separate operation and must only follow explicit user approval.

## 3. Pack updates

| Capability | Current state | Required behaviour |
|---|---|---|
| Pack-level update detection | Present in launcher state/UI | Continue checking pack metadata only |
| Update availability on Library card | Present | Show current/available version accurately |
| Automatic update application | Not allowed | Never apply without explicit approval |
| Detailed update preview | Not complete | Show changed mods, dependencies, loader and relevant file/config changes before applying |
| Individual mod update checks | Not allowed in background | User-initiated only, or part of a user-approved pack update |

Do not call Theseus' individual content-update refresh as a background startup, instance-open, or launch task.

## 4. Runtime and build validation

| Area | Evidence/state | Remaining validation |
|---|---|---|
| Theseus runtime sidecar | Integrated | Measure idle CPU, memory and startup on target hardware |
| Non-mutating mod dependency preview RPC | Implemented and CI-validated | Exercise through GUI |
| Explicit mod install RPC | Implemented | Exercise with preview approval and verify completion |
| Modpack install through Theseus | Integrated | Install the selected Waddon1 test pack |
| Library discovery | Integrated | Verify installed pack survives restart |
| Microsoft account flow | Integrated | Real sign-in and launch |
| Gameplay | Not yet tested | Reach title screen and load a disposable world |
| Linux AppImage build | Previously passed; latest documentation commit triggered fresh checks | Confirm latest PR checks |
| Linux Flatpak build | Previously passed; latest documentation commit triggered fresh checks | Confirm latest PR checks |

## 5. Recommended implementation order

1. Complete Theseus Add Mods UI by reusing the existing search presentation and Theseus' dependency resolver. Show the full dependency preview and require confirmation before installation.
2. Migrate the already-existing instance settings workflow to Theseus-backed instance metadata.
3. Add the remaining Library actions: folder, rename, duplicate and delete, using Theseus APIs rather than legacy instance storage.
4. Reassess resource packs and shaders against Theseus content APIs.
5. Run the Waddon1 acceptance test in `THESEUS_CLIENT_ACCEPTANCE_TEST.md`.
6. Only then decide whether a broader UI consistency pass is necessary.

## 6. Explicit non-goals

- Do not rebuild the legacy Modrinth search UI from scratch.
- Do not reintroduce FME as the Minecraft modpack installer or instance manager.
- Do not maintain two competing instance stores for Theseus-managed packs.
- Do not implement a second mod dependency resolver; use Theseus' preview/install functions.
- Do not automatically update individual mods.
- Do not merge either draft PR or publish a release without explicit approval.
