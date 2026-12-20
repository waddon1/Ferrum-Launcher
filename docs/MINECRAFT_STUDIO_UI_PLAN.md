# Minecraft Modpack Studio module UI plan

## Ownership

Modpack Studio remains a Minecraft-module feature. Ferrum Core supplies the application
window, navigation host, module lifecycle and permission prompts; the Minecraft module
owns Studio screens, view state, project workflows and game-specific presentation.

The current module executable is a JSON-lines RPC process, not a GUI process. Do not
embed an egui window directly in that process or make the module depend on Ferrum Core's
private GUI types. The UI migration therefore needs a versioned, declarative module UI
contribution contract rendered by the Core host, with all operations routed through the
existing permission-checked RPC adapters.

## Screen sequence

1. **Project workspace** — open/create recent Packwiz projects; show project metadata,
   validation state, refresh and export actions.
2. **Mod inventory** — list installed mods, source, version, file presence and pin state;
   support remove, pin/unpin and details.
3. **Mod discovery** — search Modrinth and CurseForge, browse compatible versions, select
   an exact version and review required dependencies before adding.
4. **Updates** — present per-mod proposals with current/available versions; require an
   explicit per-mod approval before applying.
5. **Export** — choose Packwiz archive, CurseForge ZIP or Modrinth `.mrpack`; show
   format-specific warnings and destination selection.

## Interaction and safety rules

- UI commands carry request IDs and invoke stable Minecraft RPC methods only.
- The Core host obtains filesystem paths from user-selected locations and enforces
  declared permissions before forwarding project operations.
- API credentials remain host-managed and are never returned to the UI.
- Network and write actions require explicit module permission approval.
- Long-running operations expose progress and cancellable status without blocking the UI.
- The legacy Studio remains available until every screen and workflow has parity.

## Current implementation boundary

The module already exposes project open/create/validate/refresh, metadata editing,
mod inventory, Modrinth and CurseForge discovery/add/update/pinning, and direct URL
update operations. The module UI contribution protocol and Core renderer do not exist
yet. The first UI implementation should establish that generic host contract before
moving any legacy Studio widgets.

## UI contribution contract milestone

Ferrum Core's game-neutral protocol now defines schema-v1 declarative contributions: screens, text, action, group and status nodes. Contributions are validated for module identity, schema version, unique safe identifiers, bounded element counts, bounded nesting and action metadata before rendering. UI actions remain ordinary module RPC calls and MUST pass through the host's existing permission enforcement. The Minecraft module has not yet begun publishing a contribution and the Core renderer is not yet implemented.

## First Studio UI publication

The Minecraft module now advertises `minecraft.studio.ui.describe` and returns a schema-v1 contribution with Project Workspace and Mod Inventory screens. The host client exposes a permission-checked adapter for retrieving it. This is a first static navigation contribution: project pickers, live status binding, action routing and full Studio workflow controls remain subsequent renderer/integration work.
