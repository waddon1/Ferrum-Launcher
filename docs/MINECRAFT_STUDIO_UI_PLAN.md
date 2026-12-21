# Minecraft Modpack Studio UI plan

## Goal

Make Modpack Studio a focused workspace for creating and maintaining Minecraft
modpacks. FME is the native project format and the only ongoing project-management
experience. Packwiz is an interchange format, not a second editor or management
system.

Keep the existing module RPC methods and permission model where possible; improve
how workflows are presented without introducing new UI frameworks or speculative
architecture.

## Workspace structure

Use a small number of clear screens:

1. **Project** — create or open a native FME project, show its name, selected folder,
   validation state and lockfile status.
2. **Mods** — show the active project's mod inventory first. Keep discovery/search,
   version selection and adding mods together. Make remove, pin/unpin and
   required/optional policies available from the selected mod rather than asking
   users to re-enter provider IDs.
3. **Updates** — show available changes as a reviewable list. Checking is separate
   from applying; applying requires an explicit user action.
4. **Import & Export** — import supported formats into the active FME project and
   export the active FME project to supported formats. Group Packwiz, Modrinth MRPack
   and CurseForge ZIP conversion here. Show the selected project, destination and
   format-specific limitations before execution.

There must be no separate Packwiz project editor, mod discovery, update manager or
server-preparation workspace in Modpack Studio. Users manage projects in FME after
conversion.

## Packwiz interchange requirements

The current code has Packwiz project creation/opening, maintenance, provider-specific
mod operations and Packwiz archive export. It also has an MRPack-to-Packwiz importer.
Those are legacy Packwiz workflows; they do not establish Packwiz-to-FME import or
FME-to-Packwiz export.

Packwiz folder and ZIP import are now wired into the FME Import area. The importer
validates the Packwiz index and its file hashes, converts supported Modrinth and
CurseForge metafiles into native FME dependencies, copies indexed non-mod files as
overrides, and reports custom sources and unmanaged local mod files. Folder import
uses a folder picker; ZIP import accepts a path to an archive. The reverse FME-to-Packwiz
conversion is not implemented yet.

Before removing the existing Packwiz management UI and handlers, implement and test
actual conversion in both directions:

- **Packwiz → FME:** read and validate Packwiz metadata, index, metafiles, provider
  references and overrides; convert supported project metadata and dependencies into
  an FME manifest and lockfile/project structure.
- **FME → Packwiz:** generate a valid Packwiz project/archive from the FME manifest,
  preserving supported provider references, dependencies and overrides.
- Validate paths, hashes and archive contents. Never trust paths from imported
  metadata or archives.
- Preserve information that can be represented. Detect unsupported direct URLs,
  custom sources, side metadata or fields and report them clearly; do not silently
  discard them or claim a lossless conversion.
- Conversion must not overwrite an existing project without explicit confirmation.
  Stage output and publish it only after validation succeeds.
- Add fixtures and tests for valid projects, malformed metadata, missing files,
  unsupported sources, unsafe paths and round-trip preservation of supported data.

Until both directions are implemented and tested, keep the old Packwiz backend
available as a temporary compatibility path, but do not present it as the intended
ongoing Studio workflow. Do not remove working legacy code merely to simplify the UI.

## Visual and interaction standards

- Put the active FME project identity and folder near the top of the workspace.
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

## Implementation constraints

- Reuse the current schema-v1 declarative module UI contribution and typed RPC methods.
- Keep module operations behind Core's existing permission-checked adapters.
- Do not add a new UI toolkit, generic form framework, or new FME/Core abstraction.
- Keep project folder selection explicit and persistent for the active workspace.
- Do not claim a project is active until open/inspect succeeds.
- Preserve the current FME manifest/lockfile behaviour; UI polish must not imply that
  manifest edits automatically reconcile installed files.
- Keep Packwiz as a conversion boundary. FME remains the source of truth for ongoing
  modpack development and management.

## Current state and next steps

The Studio contribution has now been split into four focused screens: Project, Mods,
Updates, and Import & Export. The Project screen owns the active folder picker; Core
restores saved module inputs across screens so actions on Mods and Import & Export
reuse that selected folder without repeating the path field. The Mods screen automatically refreshes the FME inventory when opened, supports
removing dependencies from their rows, and chains provider search → compatible
versions → add-to-project without manual project/version ID copying. Dependency policy controls use a dropdown populated from the inspected project, so
pinning and required/optional changes no longer require manual ID entry. The standalone Packwiz editor, discovery, update and server
preparation controls have been removed from the visible Studio UI; their backend
handlers remain available for compatibility while conversion is completed.

The Updates screen is intentionally an honest placeholder: a dedicated FME update
review/check/approve/apply workflow does not exist yet. The Import & Export screen
contains Packwiz folder/ZIP import, MRPack and CurseForge import/export, and native
FME server deployment. FME-to-Packwiz export is still not implemented.

Implement incrementally:

1. Complete CI and fixture validation for the Packwiz folder and ZIP import now wired
   into the FME Import area; expand coverage for CurseForge metadata and unsupported
   custom sources.
2. Implement and test FME-to-Packwiz conversion, including archive generation.
3. Test supported-data preservation and explicit handling of unsupported fields.
4. Implement FME update checking and reviewable update proposals before adding actions
   to the Updates screen.
5. Implement and test FME-to-Packwiz export, then add it to Import & Export.
6. Improve inventory row presentation with provider-friendly names and compact status
   indicators, then verify the complete flow at narrow window sizes.
7. Run module validation and CI after each structural change, then verify the result
   in the launcher at normal and narrow window sizes.

Core extraction and provider architecture work remain out of scope.
