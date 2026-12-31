# Aurora 2.0 design system

Aurora 2.0 is Ferrum's native desktop design system. GPUI is the current prototype renderer; the design language and interaction rules must remain independent of the renderer so the production UI can adopt them without rewriting game modules.

## Product principles

1. **Game-first navigation.** Library, Discover and Downloads are global destinations. Installed games appear as first-class workspaces beneath them.
2. **Actions are obvious.** Each screen has one clear primary action. Secondary actions are visually quieter; destructive actions are separated and confirmed.
3. **Progress stays visible.** Installs, updates and launches appear in a shared activity surface with phase, progress, result and a route back to the affected game.
4. **Show useful state.** Empty, loading, installed, update-available, running, failed and unsupported states each need distinct copy and next actions.
5. **Advanced controls stay out of the way.** Recovery, diagnostics, raw paths and specialist settings belong in contextual Advanced sections, not the default workflow.
6. **Native and local-first.** No embedded webview, telemetry or online dependency for ordinary navigation. Network access is limited to the operation the user requested.

## Visual foundations

| Token | Value | Use |
|---|---:|---|
| Canvas | `#0D1117` | Main application background |
| Sidebar | `#11151B` | Persistent navigation |
| Surface | `#1A2029` | Cards and grouped content |
| Elevated surface | `#202833` | Dialogs and selected panels |
| Border | `#303946` | Subtle separation |
| Primary text | `#F2F4F7` | Titles and important values |
| Secondary text | `#A2ACB8` | Supporting copy |
| Muted text | `#77818E` | Metadata and labels |
| Ferrum red | `#D94350` | Primary action and brand accent |
| Red hover | `#E45B67` | Hover/active feedback |
| Success | `#66BD8A` | Confirmed healthy state |
| Warning | `#E6B45C` | Attention required |
| Error | `#E06A70` | Failed operation |

Use red sparingly. It identifies the primary action, selected navigation and meaningful brand details; it must not become the background for every card or status.

## Layout and spacing

- Keep the global sidebar persistent and visually separate from page content.
- Provide a compact navigation mode for smaller windows; retain distinct short labels so destinations remain identifiable when the sidebar is collapsed.
- Animate sidebar width with a restrained, target-driven GPUI spring. Keep the spring ID stable so rapid toggles retarget smoothly, and respect GPUI's reduced-motion setting.
- Give navigation and action surfaces restrained hover feedback; keep the selected destination visibly distinct from hover.
- Use a consistent, compact icon vocabulary for primary destinations; keep icons visible in collapsed navigation.
- Keep sidebar destinations keyboard reachable, with arrow-key movement and Home/End navigation.
- Use a consistent content gutter and align page titles, descriptions and primary actions.
- Prefer flexible widths and scrolling over fixed-width content rows. Cards must remain usable in narrow windows and at high DPI.
- Group related controls into panels; do not turn every setting into a separate page.
- Use dialogs for short, focused tasks such as install, import, configure and confirm-delete.
- Keep long-running operations in Downloads/activity so navigation does not hide progress.
- Respect keyboard focus, tab order, Escape-to-close where safe, and visible focus indication.

## Core components

### Navigation item
Icon or compact marker, label and selected state. Selected state uses a restrained red accent and a surface change; never rely on colour alone.

### Game/module card
Artwork, game name, installed/available state, short description and one clear destination action. Artwork must use real game/module imagery with appropriate attribution; placeholders are acceptable only in the prototype.

### Primary and secondary actions
One primary action per local task group. Secondary actions use quieter surfaces. Destructive actions use explicit wording and confirmation, never ambiguous labels such as "Remove" when the effect is deletion.

### Status and activity row
Show operation name, target game, current phase, progress when measurable, and a clear success/failure outcome. Errors include a useful recovery action and expandable technical details.

### Dialog
Short title, concise explanation, focused controls, clear primary action and Cancel. Preserve form values when validation fails.

Aurora dialogs must be hosted by the shared `dialog_overlay` shell rather than implementing independent backdrops or keyboard handlers. The shared shell owns modal placement, dimmed backdrop, focus tracking and Escape dismissal; dialog builders own only their content and operation-specific state. Before production use, complete focus trapping, initial focus on the first meaningful control, and restoration to the exact invoking control on close. Escape must not dismiss a dialog while an irreversible operation is in a non-cancellable commit phase.

### Empty state
Explain why the surface is empty and provide the next useful action. Avoid decorative illustrations that displace the action.

### Module install/update permission review
Before installing or updating a module, show one permission review dialog containing the complete set of capabilities declared by that module for normal operation. For each capability, explain what it does, why the module needs it, and its scope (for example, access to the selected game directory, network access to named service endpoints, or launching the game process). The user makes one decision for the whole set: **Accept and install/update** or **Decline**. If declined, cancel the install/update; do not partially install the module or silently grant a reduced set. Do not interrupt the workflow with a sequence of individual capability prompts. On updates, review the permissions declared by the version being installed, and clearly highlight any additions or broader scopes compared with the installed version. The permission list must come from the module's validated manifest and be available before installation starts; unknown or undeclared capabilities are denied by default. The module host—not the dialog alone—must enforce grants through a capability broker, scoped handles or equivalent checks. Keep operating-system and sandbox permissions distinct: a Ferrum approval cannot override Flatpak restrictions or replace an OS portal prompt where one is required.

## Page contracts

- **Library:** installed games/modules only; open a game workspace, launch where supported, and reach its settings.
- **Discover:** browse supported games and providers; show compatibility and requirements before installation.
- **Downloads:** active and recent installs/updates, with progress and actionable failures.
- **Minecraft workspace:** Separate Featured Modrinth discovery from the installed-instance library. Make installation, launch, settings and explicit modpack updates easy to distinguish. No background individual-mod update checks.
- **Mass Effect workspace:** Show LMP, MilanHost and LMP Launcher as independently versioned components, with separate update actions and a visible game-detection/install-location state.
- **Settings:** application-wide preferences first; module-specific preferences stay in the relevant game workspace.

## Accessibility and interaction

- Never communicate state using colour alone; pair colour with text and/or an icon.
- Maintain readable contrast for secondary and muted text.
- All actions must be keyboard reachable with a visible focus state.
- Controls need clear labels and sensible hit targets.
- Loading and disabled states must explain what is happening or why an action is unavailable.
- Confirm irreversible actions and identify exactly what data will be removed.

## Production adoption gates

1. Prove the Linux renderer uses Vulkan. GPU acceleration by itself is not sufficient evidence; an OpenGL fallback does not satisfy Ferrum's Linux requirement.
2. Test Bazzite native Wayland, XWayland, HiDPI, keyboard navigation, resizing and multi-monitor behavior.
3. Validate Flatpak and AppImage packaging, permissions and runtime dependencies.
4. Connect the existing module host, account services, installation registry and task/activity model through stable Rust interfaces. The shared Core facade exposes validated installed-module discovery, the authoritative official module catalogue, and checked application-settings persistence to GPUI. Discover displays catalogue entries and published versions; settings persist memory allocation, offline mode and sandbox preference. Installation and game-module RPCs still need explicit adapters.
5. Test real Minecraft and Mass Effect workflows end to end before replacing the production egui shell.
6. Compare startup time, idle CPU, memory use and interaction latency against the current UI.
7. Verify the complete permission set is shown before install/update, decline cancels the operation cleanly, undeclared capabilities are denied, and the host enforces every accepted grant without bypassing Flatpak or OS-level restrictions.

Until these gates pass, Aurora 2.0 remains an isolated prototype and the existing production UI remains the supported interface.

## Workspace hierarchy iteration

The GPUI preview now gives Minecraft a distinct Modrinth discovery surface and installed-instance surface, each with its own heading, purpose and next action. The Mass Effect workspace groups LMP, MilanHost and LMP Launcher into independent component cards with separate version/status rows and update actions. These controls remain visual previews: they do not yet call the module host, inspect local installations, or execute updates. Do not present placeholder status as detected runtime state.
