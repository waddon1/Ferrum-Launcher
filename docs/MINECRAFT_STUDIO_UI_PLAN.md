# Minecraft Modpack Studio UI plan

## Goal

Make Modpack Studio a focused workspace for creating and maintaining Minecraft
modpacks. This is a UI cleanup, not an FME architecture project. Keep the existing
module RPC methods and permission model; improve how the workflows are presented.

## Workspace structure

Use a small number of clear screens rather than one long page of unrelated controls:

1. **Project** — create or open a project, show its name, format and selected folder,
   and display validation/lock status. FME is the native format; Packwiz is clearly
   labelled as legacy compatibility.
2. **Mods** — show the active project's mod inventory first. Keep discovery/search,
   version selection and adding mods together. Make remove, pin/unpin and required/
   optional policies available from the selected mod rather than asking users to
   re-enter provider IDs.
3. **Updates** — show available changes as a reviewable list. Checking is separate
   from applying; applying requires an explicit user action.
4. **Import & Export** — group archive import and export by format, show the selected
   project and destination, and surface format-specific limitations before execution.
5. **Packwiz compatibility** — keep existing Packwiz workflows available, but visually
   separate them from native FME project management.

Keep the number of screens modest. Do not add nested navigation or new framework
abstractions just for presentation.

## Visual and interaction standards

- Put the active project identity and folder near the top of the workspace.
- Make Create and Open the primary project actions; avoid repeating project path
  inputs throughout the page.
- Use consistent section headings, spacing and compact status labels.
- Present mods as readable rows/cards with name, provider, version and install path;
  avoid exposing raw JSON or making users copy IDs between fields.
- Put related controls together and use descriptive action labels.
- Use clear empty, loading, success and error states. Keep technical details in logs
  while showing actionable messages in the workspace.
- Ensure long lists scroll within the content area and controls wrap at narrow window
  widths.
- Keep destructive actions visually distinct and require confirmation where data can
  be lost.
- Preserve existing Packwiz functionality while improving the FME workflow.

## Implementation constraints

- Reuse the current schema-v1 declarative module UI contribution and typed RPC methods.
- Keep module operations behind Core's existing permission-checked adapters.
- Do not add a new UI toolkit, generic form framework, or new FME/Core abstraction.
- Keep project folder selection explicit and persistent for the active workspace.
- Do not claim a project is active until open/inspect succeeds.
- Preserve the current FME manifest/lockfile behaviour; UI polish must not imply that
  manifest edits automatically reconcile installed files.

## Current state and next steps

The current contribution places most FME controls into one large screen, followed by
several Packwiz groups. It exposes low-level fields such as provider project IDs and
exact version IDs, which makes routine management unnecessarily manual.

Implement the cleanup incrementally:

1. Separate project setup/opening from day-to-day mod management and archive operations.
2. Make the selected project the shared context for subsequent actions.
3. Render the mod inventory as the main workspace content and expose per-item actions.
4. Keep provider search and version selection in a compact add-mod flow.
5. Group update and import/export workflows into their own focused sections.
6. Run module UI validation and CI after each structural change, then verify the result
   in the launcher at normal and narrow window sizes.

This plan is intentionally limited to the Studio UI. Core extraction and provider
architecture work remain out of scope.
