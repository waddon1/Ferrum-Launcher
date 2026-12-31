# Aurora 2.0 production validation

## Automated
- [x] Main Ferrum binary launches Aurora by default; `src/aurora.rs` is the production UI source.
- [x] EGUI is removed from the production binary and Core library.
- [ ] `cargo check --locked --bin ferrum-launcher` on Linux.
- [ ] `cargo test --locked --bin ferrum-launcher minecraft_ui_binding_tests` on Linux.
- [ ] `cargo build --locked --release --bin ferrum-launcher` on Linux.
- [x] Keep GPUI and gpui_platform pinned to the same upstream revision.

## Desktop runtime
- [ ] Bazzite with native Wayland session.
- [ ] Bazzite under XWayland.
- [ ] Verify HiDPI scaling, resize behavior, keyboard focus and scrolling.
- [ ] Resize through narrow and wide window sizes; confirm game cards and workspace panels wrap without horizontal clipping.
- [ ] Toggle the sidebar repeatedly during its transition; confirm the spring reverses smoothly without snapping.
- [ ] Confirm navigation labels fade into compact identifiers while the sidebar width changes.
- [ ] Confirm the FERRUM wordmark and tagline fade and contract cleanly without clipping.
- [ ] Enable reduced motion and confirm the sidebar reaches its target without animated movement.
- [ ] Runtime-confirm the actual GPUI adapter/backend on Bazzite Wayland and XWayland; the compile-time environment selection is not runtime proof.
- [x] Force GPUI's Linux WGPU renderer to use Vulkan before application initialization; no OpenGL fallback is permitted.
- [ ] Measure software-rendering behavior separately, without treating it as proof of Vulkan compliance.
- [ ] Check memory use, idle CPU use, startup time and animation smoothness.

## Packaging and platform coverage
- [ ] Flatpak permissions and runtime dependencies.
- [ ] AppImage packaging.
- [ ] Windows build and window/input behavior.

## Module permission review
- [x] Discover opens a manifest-backed in-shell permission review for a selected published release.
- [x] The dialog displays the exact module/version and manifest-declared permission reasons.
- [x] Every Discover module install/update path presents the complete manifest-backed permission review before installation.
- [x] Accept invokes Core's exact-reviewed-release installer; Decline cancels without installing or granting permissions.
- [ ] The review appears on every update, including unchanged permission sets, and highlights added or broadened permissions.
- [ ] Invalid, unknown or undeclared capabilities fail closed.
- [ ] Runtime filesystem, network, process and secret access is enforced by the module host, not trusted to the UI.
- [ ] Ferrum approval does not bypass Flatpak or operating-system permissions.

## Library and module management
- [x] Library filters All games, Minecraft, Mass Effect and other installed modules.
- [x] Library shows the selected active version once per module and displays its enabled/disabled state.
- [x] The sidebar only exposes installed, enabled game workspaces.
- [x] Module Store and Manage Modules are separate destinations.
- [x] Manage Modules lists installed versions and allows a valid installed version to be selected as active.
- [x] Enable/disable changes are persisted by Core without removing module files or user data.
- [x] Version removal requires explicit confirmation and revokes version-scoped grants.
- [ ] Runtime-verify active-version selection, enable/disable and removal on Bazzite; confirm removal does not touch game installs, save data, Steam credentials or module-owned data outside the selected version directory.

## Core integration
- [x] GPUI links against the Ferrum Core library facade rather than duplicating module logic.
- [x] Library inventory is loaded from the validated Core module registry on startup.
- [x] Refresh reloads the actual installed-module inventory and surfaces discovery errors.
- [ ] Core library facade and production Aurora binary compile for the production Linux target without regressions.
- [x] Discover fetches the authoritative combined official module catalogue through Core and renders validated module metadata and non-yanked published version labels.
- [x] Discover selects a specific non-yanked release and opens its manifest-backed permission review.
- [x] Core prepares a permission review from the exact validated target manifest before package download or installation filesystem mutation.
- [x] Core re-fetches release metadata and the manifest after consent with intermediary HTTP caches bypassed and refuses changes; the installer independently fetches and verifies the manifest against the reviewed copy.
- [x] Core persists the complete declared permission set for the installed version and removes the newly installed version if grant persistence fails.
- [x] GPUI Discover renders the Core-provided review and calls the reviewed install API only after explicit acceptance.
- [x] Accepted installs and updates use Core's reviewed installer and persist the complete manifest-declared permission set.
- [x] Downloads receives live package-transfer byte progress and installation completion/error state.
- [x] Downloads supports per-install cancellation through the streamed package transfer.
- [x] Downloads persists installed, updated, failed and cancelled task history locally (newest 100 records) and reloads it at startup.
- [x] GPUI loads the native Minecraft module's validated declarative UI contribution through Ferrum Core.
- [x] GPUI renders module-supplied Featured, Browse, Instances, Manage Content and Settings screens.
- [x] Modrinth and CurseForge search results expose provider versions and native install actions.
- [x] Local MRPack and CurseForge ZIP inputs can use the desktop archive picker and native install RPCs.
- [x] Native module file and folder picker controls open the system chooser and store the selected path.
- [x] Provider project links open in the system browser after HTTP(S) URL validation.
- [x] Native Minecraft UI binding tests cover nested input/item/version substitution, missing values and install/update task classification.
- [x] Native instance actions are rendered from the module contribution: list, Play, Stop, inspect, rename, duplicate, delete and launch settings.
- [x] Explicit modpack update check/apply and per-instance mod/resource-pack/shader-pack actions are dispatched through the native module client.
- [x] GPUI dispatch validates actions against the contributed UI and preserves module-host permission checks.
- [x] Native module installer progress notifications are forwarded by Core and displayed as stage, byte and file-count progress in GPUI.
- [x] Core exposes a game-neutral validated module UI contribution and action-dispatch facade while retaining the Minecraft compatibility wrappers.
- [x] Aurora loads the Mass Effect module's declarative UI contribution and renders its installation discovery, LMP installation and update screens.
- [x] Mass Effect UI actions dispatch through Core's declared-action validation and permission-checked module host.
- [ ] Verify Mass Effect Steam/Proton detection, fresh LMP installation, LMP delta update, independent MilanHost/LMP Launcher updates and launch on Bazzite.
- [ ] Verify the installed Minecraft module package includes merged PR #56 and emits progress frames during actual Modrinth/CurseForge installs.
- [ ] Verify Modrinth and CurseForge search, sign-in, downloads, install, update transactions and launch against real provider accounts on Bazzite Flatpak; confirm live progress from the module binary.
- [ ] Verify archive import, instance lifecycle and content management on Bazzite Flatpak.
- [x] Module-contribution text fields support keyboard caret movement, Shift selection, select-all, copy/cut/paste, Unicode-safe insertion and deletion; unit tests cover UTF-8 boundaries and replacement.
- [ ] Verify text input at runtime with IME composition, mouse caret positioning/selection, clipboard integration and Steam Deck keyboard on Bazzite.
- [x] Mass Effect workspace performs a permission-checked `module.ui.describe` handshake and displays reported screen titles.
- [ ] Mass Effect detection, LMP installation, independent MilanHost/LMP Launcher updates and installation-registry status use the module RPC.
- [x] Settings read and persist memory allocation, offline mode and sandbox preference through Ferrum Core; failed saves revert the in-memory value and surface an error.
- [x] Settings loads the saved Microsoft/Minecraft account identity through Core without exposing access or refresh tokens to the UI.
- [x] Microsoft sign-in starts the OAuth device-code flow, displays Microsoft's verification URL and user code, and completes the Xbox Live/XSTS/Minecraft Services exchange through Core.
- [x] Microsoft session refresh is exposed through Core and reports invalid/expired sessions without displaying or leaking credentials.
- [x] Sign-out removes the encrypted local account token file after explicit confirmation.
- [ ] Test Microsoft device-code sign-in, token refresh, encrypted credential persistence and sign-out on Bazzite with a real eligible Minecraft Java account.
- [ ] Test Microsoft sign-in cancellation, expired device codes, network errors and missing Xbox/Minecraft entitlement responses.

## Integration gate
Aurora is now the production shell. Do not publish a release until automated builds pass and the remaining desktop and real-module workflows below have been tested. A CI pass is not a substitute for Bazzite runtime testing.

## Update permission preview
- [ ] Update review identifies the target version and highlights newly requested or expanded permissions.
- [ ] Update review uses “Accept and update”; declining leaves the installed version and its grants unchanged.


## Permission review modal
- [ ] Open the install review and verify it is centred above the entire application.
- [ ] Verify the backdrop dims the sidebar and page content without allowing clicks through.
- [ ] Open the update review and verify the newly requested permission remains highlighted.
- [ ] Press Escape and verify the modal closes without granting permissions or starting an operation.
- [ ] Verify Decline leaves the installed module unchanged; verify accepted installation writes the selected release and reviewed grants.
- [ ] Verify the modal remains usable at narrow window sizes and with keyboard navigation.

## Shared dialog behavior
- [ ] Every Aurora dialog is rendered through the shared `dialog_overlay` shell; no dialog creates a separate backdrop or Escape handler.
- [ ] Opening a dialog moves focus to its tracked modal container, and closing restores focus to the exact invoking control (including Escape, Decline and Accept).
- [ ] Tab and Shift+Tab remain within the active modal dialog; verify wrapping in both directions.
- [ ] Escape dismisses cancellable dialogs and does not interrupt a non-cancellable commit phase.
- [ ] Backdrop interaction cannot activate controls behind the dialog.
- [ ] Verify focus order and visible focus indicators with keyboard-only navigation.

## Responsive permission modal
- [ ] At a narrow window width, the permission modal remains within the viewport with visible outer margins.
- [ ] At narrow widths, permission descriptions and scope labels remain readable without horizontal clipping.
- [ ] Footer text and actions wrap cleanly when they cannot fit on one row.
- [ ] At standard desktop widths, the modal remains capped at its intended 680 px maximum width.

## Permission dialog keyboard loop
- [x] Permission review opening moves focus to Decline; runtime keyboard verification remains outstanding.
- [ ] Tab moves focus between Decline and the primary action without reaching controls behind the modal.
- [ ] Shift+Tab cycles in the reverse direction between the same two actions.
- [x] Escape closes the dialog and restores focus to the exact Discover install/update trigger; runtime keyboard verification remains outstanding.
- [x] Accept and Decline close the dialog and restore focus to its exact Discover trigger; runtime verification remains outstanding.
- [ ] Focus indicators remain visible on both actions.

- [ ] Clicking the dimmed backdrop does not activate or dismiss underlying page controls.

## Game workspace hierarchy
- [ ] Minecraft presents Modrinth discovery separately from the installed-instance library.
- [ ] Minecraft copy distinguishes pack installation from actions on existing instances.
- [ ] No background individual-mod update checks are implied by the workspace.
- [ ] Mass Effect presents LMP, MilanHost and LMP Launcher as independently versioned components.
- [ ] Each Mass Effect component has its own status/version and update action; one component's update does not imply the others are updated.
- [ ] Module workspace state is derived from live module RPC results; never show a connected screen as proof that a game installation was detected or updated.
- [ ] Workspace cards remain readable at narrow widths and high DPI.


## Game artwork

- [ ] Open Library and confirm Minecraft and Mass Effect cards request their official artwork through GPUI's native image loader.
- [ ] Confirm artwork attribution is visible below each image and is not clipped at card or workspace boundaries.
- [ ] Open Discover and confirm the same artwork appears on official module cards.
- [ ] Open Minecraft and Mass Effect workspaces and confirm the matching artwork appears in each module header.
- [ ] Launch Aurora without network access and confirm artwork failures show the fallback without blocking navigation or module actions.
- [ ] Simulate an unavailable image URL and confirm the card remains correctly sized and readable.
- [ ] Confirm artwork loading does not introduce a webview, telemetry, or background polling.
