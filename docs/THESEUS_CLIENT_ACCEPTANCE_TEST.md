# Theseus Minecraft Client Acceptance Test

This is the end-to-end acceptance test for the Theseus runtime and launcher integration in PRs #34 and #35. Use Waddon1's Performance Modpack as the real Modrinth test project.

## Test project

- Modrinth project: https://modrinth.com/modpack/waddon1sperformancemodpack
- Project slug: `waddon1sperformancemodpack`
- Primary release: **5.4.7**, Minecraft **26.3**, **Fabric**.
- Compatibility regression release: **4.11.4**, Minecraft **1.21.11**, **Fabric**.
- The pack is client-side and is designed with Steam Deck optimisation in mind.

Always re-check the Modrinth version list before a test run. Select the exact release/version ID shown by Modrinth at test time; do not silently substitute a beta or a different Minecraft version.

## Preconditions

- Build and install the app from the current `theseus-launcher-integration` branch.
- Install the matching Minecraft module/runtime from `theseus-runtime-integration`.
- Use a clean Ferrum data directory or a uniquely named test instance. Do not overwrite an existing user instance.
- Ensure the user has approved the module permissions required for reading/writing instance data, network access, and stored credentials.
- Have a valid Microsoft account available for Minecraft launch testing.
- Record the launcher commit, module version, OS, GPU/driver, Java runtime, and selected Modrinth version ID.

## Test A — primary 26.3 release

1. Open Featured and confirm Waddon1's Performance Modpack is listed.
2. Select release 5.4.7 for Minecraft 26.3 / Fabric.
3. Install under a distinct name, e.g. `Ferrum Acceptance - Waddon Performance 26.3`.
4. Verify the UI reports installation progress and a terminal success/failure result.
5. Open Library and verify the instance name, pack version, Minecraft version, Fabric loader, and icon are correct.
6. Open Manage Mods and verify the installed inventory is populated and consistent with the pack.
7. Sign in to Microsoft if needed, then launch the instance.
8. Verify Minecraft reaches the title screen without a crash. Create or open a disposable test world and verify it reaches in-game.
9. Exit normally. Reopen Library and confirm the instance remains present and launchable.

## Test B — 1.21.11 compatibility release

Repeat Test A using release 4.11.4 for Minecraft 1.21.11 / Fabric, with a separate instance name. This checks that the installer and runtime are not accidentally tied to the year-based 26.x version scheme.

## Test C — instance and mod management

On a disposable test instance:

- Disable a non-essential, unlocked mod; verify the state persists after reload.
- Re-enable it; verify the state persists after reload.
- Remove a non-essential, unlocked mod only after explicit confirmation; verify it disappears from the inventory.
- Verify locked pack content cannot be toggled or removed.
- Verify management actions are blocked while the game is running.
- Verify no individual-mod update scan is started automatically.

Do not remove core loader/API dependencies from the main test installation. If no safe optional mod is available, record this test as not run rather than risking the test pack.

## Test D — pack update safety

- Verify pack-level update availability is displayed when Modrinth reports a newer compatible release.
- Verify the launcher does not apply an update automatically.
- Verify update application is not exposed until a detailed preview and explicit approval flow are implemented.
- Verify no independent mod updates are checked automatically.

## Evidence and result

Record each test as **PASS**, **FAIL**, or **NOT RUN**. For failures, include the exact error text, relevant launcher log, module/runtime log, and screenshots where useful. A green CI build is not a substitute for these runtime tests.

## Merge gate

Do not mark PR #34 or #35 ready to merge until:

- Module and launcher CI pass on the final PR heads.
- Test A passes.
- Test B passes, or the team explicitly records a scoped compatibility limitation.
- Test C passes for all actions that are exposed in the UI.
- Update behaviour meets Test D.
- Remaining UI migration gaps are either completed or explicitly excluded from the release scope.
