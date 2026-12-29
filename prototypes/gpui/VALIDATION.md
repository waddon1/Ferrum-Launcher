# Aurora 2.0 validation

## Automated
- [ ] `cargo check --manifest-path prototypes/gpui/Cargo.toml` on Linux.
- [ ] Keep GPUI and gpui_platform pinned to the same upstream revision.

## Desktop runtime
- [ ] Bazzite with native Wayland session.
- [ ] Bazzite under XWayland.
- [ ] Verify HiDPI scaling, resize behavior, keyboard focus and scrolling.
- [ ] Resize through narrow and wide window sizes; confirm game cards and workspace panels wrap without horizontal clipping.
- [ ] Toggle the sidebar repeatedly during its transition; confirm the spring reverses smoothly without snapping.
- [ ] Confirm navigation labels fade into compact identifiers while the sidebar width changes.
- [ ] Confirm the FERRUM wordmark and tagline fade and contract cleanly without clipping.
- [ ] Enable reduced motion and confirm the sidebar reaches its target without animated movement.
- [ ] Confirm the actual GPUI rendering backend on Linux; GPU acceleration alone does not prove Vulkan is used.
- [ ] Enforce Ferrum's Vulkan-only Linux requirement before production adoption; reject an OpenGL backend rather than silently falling back to it.
- [ ] Measure software-rendering behavior separately, without treating it as proof of Vulkan compliance.
- [ ] Check memory use, idle CPU use, startup time and animation smoothness.

## Packaging and platform coverage
- [ ] Flatpak permissions and runtime dependencies.
- [ ] AppImage packaging.
- [ ] Windows build and window/input behavior.

## Module permission review
- [ ] Discover page can open the in-shell permission review preview and both choices update the status line correctly.
- [ ] The preview is clearly marked as a UI preview and never claims to install a module.
- [ ] Every module install and update presents one complete permission-review dialog before any side effect.
- [ ] Accept proceeds with the exact reviewed version and permission set; Decline cancels without partial installation or mutation.
- [ ] The review appears on every update, including unchanged permission sets, and highlights added or broadened permissions.
- [ ] Invalid, unknown or undeclared capabilities fail closed.
- [ ] Runtime filesystem, network, process and secret access is enforced by the module host, not trusted to the UI.
- [ ] Ferrum approval does not bypass Flatpak or operating-system permissions.

## Core integration
- [x] GPUI links against the Ferrum Core library facade rather than duplicating module logic.
- [x] Library inventory is loaded from the validated Core module registry on startup.
- [x] Refresh reloads the actual installed-module inventory and surfaces discovery errors.
- [ ] Core library facade compiles for the production Linux target and does not regress the existing binary.
- [x] Discover fetches the authoritative combined official module catalogue through Core and renders validated module metadata and non-yanked published version labels.
- [ ] Discover provides release detail inspection and permission review for a selected exact release.
- [x] Core prepares a permission review from the exact validated target manifest before package download or installation filesystem mutation.\n- [x] Core re-fetches release metadata and the manifest after consent and refuses changes; the installer independently verifies the manifest against the reviewed copy.\n- [x] Core persists the complete declared permission set for the installed version and removes the newly installed version if grant persistence fails.\n- [ ] GPUI Discover presents the Core-provided review and calls the reviewed install API only after explicit acceptance.
- [ ] Accepted installs and updates use the existing Core installer, permission store and host enforcement.
- [ ] Downloads subscribes to real task progress, cancellation and completion/error events.
- [x] Minecraft instance inventory uses the existing permission-checked module client; it refreshes when the workspace opens and on explicit refresh.
- [ ] Minecraft launch, install, update, and instance mutation actions use the existing module client and Theseus RPC.
- [x] Mass Effect workspace performs a permission-checked `module.ui.describe` handshake and displays reported screen titles.
- [ ] Mass Effect detection, LMP installation, independent MilanHost/LMP Launcher updates and installation-registry status use the module RPC.
- [x] Settings read and persist memory allocation, offline mode and sandbox preference through Ferrum Core; failed saves revert the in-memory value and surface an error.

## Integration gate
Do not replace the production egui shell until the prototype has passed the desktop checks and every existing module host, account, installation, update, launch and settings flow has been connected and regression-tested.

## Update permission preview
- [ ] Update review identifies the target version and highlights newly requested or expanded permissions.
- [ ] Update review uses “Accept and update”; declining leaves the installed version and its grants unchanged.


## Permission review modal
- [ ] Open the install review and verify it is centred above the entire application.
- [ ] Verify the backdrop dims the sidebar and page content without allowing clicks through.
- [ ] Open the update review and verify the newly requested permission remains highlighted.
- [ ] Press Escape and verify the modal closes without granting permissions or starting an operation.
- [ ] Verify Decline leaves the installed module unchanged; verify the preview accept action does not claim to perform a real install or update.
- [ ] Verify the modal remains usable at narrow window sizes and with keyboard navigation.

## Shared dialog behavior
- [ ] Every Aurora dialog is rendered through the shared `dialog_overlay` shell; no dialog creates a separate backdrop or Escape handler.
- [ ] Opening a dialog moves focus to its tracked modal container, and closing restores focus to the exact invoking control (including Escape, Decline and Accept).
- [ ] Tab and Shift+Tab remain within the active modal dialog; verify wrapping in both directions.
- [ ] Tab and Shift+Tab remain within the active modal dialog.
- [ ] Escape dismisses cancellable dialogs and does not interrupt a non-cancellable commit phase.
- [ ] Backdrop interaction cannot activate controls behind the dialog.
- [ ] Verify focus order and visible focus indicators with keyboard-only navigation.

## Responsive permission modal
- [ ] At a narrow window width, the permission modal remains within the viewport with visible outer margins.
- [ ] At narrow widths, permission descriptions and scope labels remain readable without horizontal clipping.
- [ ] Footer text and actions wrap cleanly when they cannot fit on one row.
- [ ] At standard desktop widths, the modal remains capped at its intended 620 px maximum width.

## Permission dialog keyboard loop
- [ ] Opening either permission preview places keyboard focus on Decline.
- [ ] Tab moves focus between Decline and the primary action without reaching controls behind the modal.
- [ ] Shift+Tab cycles in the reverse direction between the same two actions.
- [ ] Escape closes the dialog and restores focus to the exact install/update trigger.
- [ ] Activating either action closes the dialog and restores focus to its trigger.
- [ ] Focus indicators remain visible on both actions.

- [ ] Clicking the dimmed backdrop does not activate or dismiss underlying page controls.

## Game workspace hierarchy
- [ ] Minecraft presents Modrinth discovery separately from the installed-instance library.
- [ ] Minecraft copy distinguishes pack installation from actions on existing instances.
- [ ] No background individual-mod update checks are implied by the workspace.
- [ ] Mass Effect presents LMP, MilanHost and LMP Launcher as independently versioned components.
- [ ] Each Mass Effect component has its own status/version and update action; one component's update does not imply the others are updated.
- [ ] Prototype-only status is clearly distinguished from live installation detection or module-host state.
- [ ] Workspace cards remain readable at narrow widths and high DPI.
