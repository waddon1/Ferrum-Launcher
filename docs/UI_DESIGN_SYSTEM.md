# Ferrum UI Design System

**Status:** Design standard for new UI work; implementation is being introduced incrementally.  
**Design direction:** Aurora — a restrained, layered slate interface with configurable accent colour.  
**Inspiration:** Firefox's design language (clarity, rounded surfaces, subtle layering and disciplined interaction states), adapted to Ferrum rather than copied.

This document is the shared visual and interaction contract for Ferrum Core and every first-party or third-party game module. New screens should follow it from their first implementation. Existing screens should migrate as they are touched by the UI refresh.

## 1. Design goals

Ferrum should feel like one coherent desktop application, regardless of which game module is active.

- Clear hierarchy: users can immediately distinguish navigation, page titles, primary actions, content and secondary information.
- Calm surfaces: use a small number of related surface levels rather than many competing panels.
- Consistent controls: the same action should look and behave the same in every module.
- Purposeful colour: accent colour communicates focus, selection and primary action; status colours communicate meaning.
- Dense enough for mod management, but never cramped or visually noisy.
- Responsive and usable at different window sizes and display scales, including Steam Deck / Gamescope-sized layouts.
- Accessible interaction: keyboard focus, readable contrast, clear disabled and error states, and labels that do not rely on colour alone.

## 2. Ownership and architecture

### Ferrum Core owns the shared system

Core is the source of truth for:
- Theme selection and theme tokens (palette, typography, spacing, radii, borders and elevation).
- Shared component appearance and interaction states.
- Application shell, global navigation, page framing, dialogs, notifications and common settings surfaces.
- Accessibility defaults and common layout behaviour.
- The versioned module UI contract and its generic renderer.

A visual change to the shared system should be made in Core and then flow through to module-contributed screens.

### Modules own game-specific content

A module owns:
- Game-specific pages, workflows, domain terminology and data presentation.
- Which shared controls are used and how they are arranged to complete a game-specific task.
- Game-specific illustrations or status information where genuinely useful.

A module must not create a parallel Ferrum theme or redefine the shared visual language.

### Process and protocol boundary

Modules are separate executables communicating with Core through the versioned JSON-lines protocol. The UI contract must therefore remain data-oriented and must not expose egui types, Core Rust structs, global event enums or implementation-specific widget objects over RPC.

Module UI descriptions should express semantic intent (for example: page title, description, primary action, secondary action, status, grouping and selection), not hard-coded pixel styling. Core translates supported semantic descriptions into the active theme.

Where the current protocol does not yet expose a needed semantic component or state, document and implement a versioned protocol extension in Core before relying on a module-specific workaround. Do not silently add incompatible fields or assume every proposed component already exists.

## 4. Application information architecture

Ferrum uses one global navigation model shared by every game module. Modules contribute game-specific data and workflows to these shared destinations; they must not create competing top-level launcher areas.

### Global navigation

The standard primary navigation is:

1. **Library** — installed games and their game-specific overview pages.
2. **Modpacks** — a unified workspace for instances, modpacks and mod lists across all installed game modules.
3. **Modules** — discovery, installation, updating and removal of Ferrum game integrations.
4. **Settings** — launcher-wide configuration, including module permissions.

Core owns the navigation shell, routing, page framing, selection state and shared presentation. Modules provide capabilities and data through the supported module contract.

### Library: installed games

Library represents games that Ferrum can currently manage, not the module catalogue itself.

- Show one game entry/card for each installed and recognised game integration.
- Use game artwork as the primary visual identifier, with the game title clearly visible.
- Show concise module/integration status and relevant game-management status, such as available updates, where supported.
- Selecting a game opens a shared game overview destination populated with that module's supported capabilities.
- The overview may expose game-specific shortcuts, installed instances, modpacks, mod lists, mods and maintenance actions where the module supports them.
- Provide clear empty, unavailable and error states when a game or integration cannot be detected.

Game artwork and metadata should be supplied through trusted Core metadata or the module's declared metadata contract. Modules must not independently replace the Library layout.

### Modpacks: unified cross-game workspace

Modpacks is one Core-owned workspace spanning all installed game modules. It must not split into separate top-level Modpacks pages for each game.

- Provide a prominent game filter at the top. Its default option is **All games**; other options represent installed game integrations.
- Changing the filter scopes the content consistently across the entire workspace.
- Provide clear content categories or filters for **Instances**, **Modpacks** and **Mod lists**.
- The All games view aggregates compatible entries from every installed module. Each entry must identify its owning game.
- A selected game filter shows only entries belonging to that game.
- Support common actions such as viewing, creating, importing, launching, updating, editing and removing entries only where the relevant module advertises and implements those capabilities.
- Do not imply that every game supports the same instance or modpack concepts. Modules may expose different capabilities; Core should present supported actions and explain unavailable ones without inventing parity.
- Keep sorting, search, empty states and status presentation consistent across game filters.

Core owns aggregation, filtering, common presentation and navigation. Modules own game-specific instance/modpack semantics and operations. The module protocol must expose the data and capabilities required by this workspace; do not bypass the protocol with direct module-specific UI assumptions.

### Modules: integration management

Modules is the place to manage Ferrum integrations themselves, not installed games or their mod content.

- Discover and browse available game modules.
- Install, update and uninstall modules.
- Display module name, supported game, installed version, compatibility and installation state when known.
- Provide module details, supported capabilities and relevant diagnostic information.
- Keep module lifecycle actions distinct from game installation, modpack and mod lifecycle actions.

Core owns the module catalogue presentation, lifecycle workflow and compatibility checks. A module's presence in this area does not by itself mean its game is installed or currently manageable.

### Settings: launcher configuration and permissions

Settings owns launcher-wide configuration. Module permissions belong here rather than being scattered through individual module pages.

- Provide a **Modules & Permissions** settings area with a per-module permission view.
- Show each permission's purpose, scope and current grant state in understandable language.
- Potential permission categories include access to game installation locations, managed files, network access and launching or interacting with external applications, but only where those capabilities exist in the actual security model.
- Allow users to review and revoke grants, and reset permissions where supported.
- Explain when a permission is required for a feature and what will stop working if it is denied.
- Do not display a permission toggle unless Core can enforce the corresponding boundary.

Core must own permission policy, persistence, prompts and enforcement. A UI toggle alone is not a security boundary; module isolation and host-side capability checks must enforce the grant. Modules must not be trusted to self-authorise or override Core policy.

### Cross-area consistency

- Use the same game identity, artwork, naming and status language across Library, Modpacks and Modules.
- Make the distinction between a **game**, its **Ferrum module**, and its **instances/modpacks/mod lists** explicit.
- Use stable game/module identifiers rather than display names as internal keys.
- Preserve useful filter and navigation context when moving between related views.
- Do not show duplicate top-level navigation entries contributed by modules.
- New modules must declare the metadata and capabilities needed to appear correctly in shared Core views.

## 4. Aurora visual language

### Surfaces

Use a small, predictable surface hierarchy:
1. **Application background:** deepest neutral surface.
2. **Navigation surface:** subtly distinct from the page background.
3. **Content surface:** cards and grouped content, separated with restrained borders.
4. **Interactive surface:** controls with clear inactive, hover, focus and pressed states.
5. **Overlay surface:** dialogs, popovers and menus with stronger separation from the page.

Avoid stacking cards inside cards without a clear information hierarchy. Prefer whitespace and section headings over unnecessary containers. Borders should define structure quietly, not outline every element.

### Colour

- Use semantic theme tokens, never module-local hard-coded palette values for ordinary UI.
- The user's configured accent is the single source for primary actions, selection, links and focus indication.
- Keep neutral surfaces low-saturation and related in hue.
- Reserve status colours for status: success, warning, danger and informational states.
- Status must also have text or an icon; colour alone is insufficient.
- Text has primary, secondary and muted levels. Muted text must remain readable.
- Do not use the accent as a large decorative fill across whole pages.

The current dark implementation in `src/gui/theme.rs` is the initial Aurora baseline, not a frozen final palette. Token names and values may evolve centrally. Modules must not depend on literal RGB values.

### Typography

Use the shared type scale and font configuration supplied by Core:
- Page title: strongest heading on the page.
- Section heading: identifies a meaningful content group.
- Body: default explanatory and data text.
- Secondary: supporting descriptions and metadata.
- Small / monospace: compact metadata, version identifiers, paths and technical values.

Use sentence case for labels and headings. Avoid excessive bold text, all-caps labels and multiple competing heading sizes. Technical values may use monospace where it improves scanning.

### Shape, spacing and elevation

- Prefer rounded corners consistent with the shared component library.
- Use a consistent spacing scale; do not introduce arbitrary per-module spacing values.
- Controls should have comfortable hit targets and consistent internal padding.
- Use subtle borders and restrained shadows/elevation only where they clarify layering.
- Do not use decorative gradients, glow effects or heavy shadows as a substitute for hierarchy.

Exact numeric tokens are implementation details owned by Core and may change. Modules should consume semantic components and layout primitives rather than copy token values.

## 5. Component and interaction standards

Use Core-provided components or the generic module renderer's supported semantic equivalents whenever available.

| Element | Standard |
| --- | --- |
| Primary action | One visually dominant action for the current task or section. Use the shared primary treatment. |
| Secondary action | Lower visual emphasis; use for alternatives and supporting operations. |
| Destructive action | Clearly identified as destructive, separated from routine actions and confirmed when the operation is consequential. |
| Navigation | Consistent labels, selected state and focus treatment. Do not invent module-specific navigation styles. |
| Cards / groups | Shared surface, border, radius and padding. Avoid nested-card overuse. |
| Inputs | Persistent labels, clear validation, disabled and focus states; placeholder text is not a label. |
| Status | Shared semantic status treatment with text; do not communicate state by colour alone. |
| Progress | Indicate what is progressing and show determinate progress only when the underlying operation provides it. |
| Empty state | Explain what is absent and provide a relevant next action when one exists. |
| Error state | Explain the problem in user-facing language and provide recovery guidance where possible. Do not expose secrets or raw internal traces. |
| Dialog / confirmation | Use Core's shared overlay and button ordering. Make the consequence and affected target explicit. |
| Tooltips | Supplement, never replace, visible labels for important actions. |

### Interaction states

Every interactive component must have deliberate:
- Default / inactive state.
- Hover state where a pointer is available.
- Keyboard focus-visible state.
- Pressed / active state.
- Selected / expanded state where applicable.
- Disabled state that remains legible.
- Loading / busy state where an operation is asynchronous.

Do not make decorative containers appear clickable. Do not use hover as the only way to reveal essential information or actions. Preserve keyboard navigation and sensible tab order.

## 6. Layout and responsive behaviour

- Keep a consistent page frame: title and optional description first, primary page actions clearly grouped, then the page content.
- Align related controls and content to a shared layout grid.
- Prefer flexible/wrapping layouts over fixed widths that break at smaller window sizes.
- Avoid horizontal overflow for normal workflows.
- Long paths, IDs, URLs and technical output must wrap, truncate safely or provide an explicit copy/view affordance.
- On narrow layouts, move secondary actions into an appropriate overflow or stacked layout; never let them overlap titles or primary content.
- Scrollable content should retain comfortable gutters so scrollbars do not obscure card edges or controls.

## 7. Module author checklist

Every new module UI contribution must satisfy the following:

- [ ] Uses Core's module UI contract and supported semantic components.
- [ ] Does not define its own palette, typography scale, spacing scale, radii or global control styles.
- [ ] Uses shared primary, secondary and destructive action semantics.
- [ ] Uses shared status, loading, empty, error and confirmation patterns.
- [ ] Has clear page titles, section hierarchy and concise labels.
- [ ] Works at narrow window sizes and common display scaling.
- [ ] Supports keyboard navigation and visible focus.
- [ ] Does not rely on colour, hover or icons alone to convey essential meaning.
- [ ] Keeps game-specific styling limited to content that genuinely requires it; any branded accent treatment must remain compatible with the user's Core theme.
- [ ] Has been reviewed in both normal and constrained window sizes.
- [ ] Does not claim progress, success or cancellation states that the underlying operation cannot guarantee.

A module should be considered visually integrated only when its screens look and behave like part of Ferrum, not like an embedded third-party application.

## 8. Adding or changing shared components

When a module needs a reusable UI pattern:
1. Check whether Core already provides the component or a semantic equivalent.
2. If not, propose the component at the Core level, including its purpose, states, accessibility behaviour and data contract.
3. Add or extend the versioned module UI protocol if modules need to request it.
4. Implement the renderer and theme mapping in Core.
5. Update this document and any protocol documentation.
6. Migrate module usage to the shared component.

Do not add a one-off module implementation of a generally reusable Ferrum control simply to avoid extending Core.

## 9. Theme variants

Aurora dark is the initial target for the current refresh. The architecture should keep theme values central so additional variants can be added without module changes.

Future variants may include a light theme and alternative restrained accent presets. Theme variants must preserve the same semantic tokens, component hierarchy, contrast expectations and interaction states. A module must never assume that the application is dark or that a particular accent hue is active.

## 10. Implementation status

This document describes the target standard, not a claim that every item is already implemented.

The current UI refresh PR establishes an initial dark palette, rounded shared controls, spacing and typography refinements, and begins routing declarative module cards and primary buttons through Core styling. Full application-shell, dialog, settings, light-theme and module-screen coverage remains follow-up work.

As Core's shared component and module UI contracts mature, update this document with the actual supported semantic components and protocol version. Keep proposed/future capabilities clearly distinguished from implemented ones.

## 11. Change policy

This is a living design standard. Changes to shared tokens or components should be made centrally and should preserve compatibility for installed modules wherever possible. Breaking changes to the module UI protocol require explicit versioning, migration notes and a compatibility strategy.

When a design decision is not covered here, prefer the simplest accessible solution that reuses existing Core patterns. Add a rule here when a decision is likely to affect more than one screen or module.


### Surfaces

Use a small, predictable surface hierarchy:
1. **Application background:** deepest neutral surface.
2. **Navigation surface:** subtly distinct from the page background.
3. **Content surface:** cards and grouped content, separated with restrained borders.
4. **Interactive surface:** controls with clear inactive, hover, focus and pressed states.
5. **Overlay surface:** dialogs, popovers and menus with stronger separation from the page.

Avoid stacking cards inside cards without a clear information hierarchy. Prefer whitespace and section headings over unnecessary containers. Borders should define structure quietly, not outline every element.

### Colour

- Use semantic theme tokens, never module-local hard-coded palette values for ordinary UI.
- The user's configured accent is the single source for primary actions, selection, links and focus indication.
- Keep neutral surfaces low-saturation and related in hue.
- Reserve status colours for status: success, warning, danger and informational states.
- Status must also have text or an icon; colour alone is insufficient.
- Text has primary, secondary and muted levels. Muted text must remain readable.
- Do not use the accent as a large decorative fill across whole pages.

The current dark implementation in `src/gui/theme.rs` is the initial Aurora baseline, not a frozen final palette. Token names and values may evolve centrally. Modules must not depend on literal RGB values.

### Typography

Use the shared type scale and font configuration supplied by Core:
- Page title: strongest heading on the page.
- Section heading: identifies a meaningful content group.
- Body: default explanatory and data text.
- Secondary: supporting descriptions and metadata.
- Small / monospace: compact metadata, version identifiers, paths and technical values.

Use sentence case for labels and headings. Avoid excessive bold text, all-caps labels and multiple competing heading sizes. Technical values may use monospace where it improves scanning.

### Shape, spacing and elevation

- Prefer rounded corners consistent with the shared component library.
- Use a consistent spacing scale; do not introduce arbitrary per-module spacing values.
- Controls should have comfortable hit targets and consistent internal padding.
- Use subtle borders and restrained shadows/elevation only where they clarify layering.
- Do not use decorative gradients, glow effects or heavy shadows as a substitute for hierarchy.

Exact numeric tokens are implementation details owned by Core and may change. Modules should consume semantic components and layout primitives rather than copy token values.

## 5. Component and interaction standards

Use Core-provided components or the generic module renderer's supported semantic equivalents whenever available.

| Element | Standard |
| --- | --- |
| Primary action | One visually dominant action for the current task or section. Use the shared primary treatment. |
| Secondary action | Lower visual emphasis; use for alternatives and supporting operations. |
| Destructive action | Clearly identified as destructive, separated from routine actions and confirmed when the operation is consequential. |
| Navigation | Consistent labels, selected state and focus treatment. Do not invent module-specific navigation styles. |
| Cards / groups | Shared surface, border, radius and padding. Avoid nested-card overuse. |
| Inputs | Persistent labels, clear validation, disabled and focus states; placeholder text is not a label. |
| Status | Shared semantic status treatment with text; do not communicate state by colour alone. |
| Progress | Indicate what is progressing and show determinate progress only when the underlying operation provides it. |
| Empty state | Explain what is absent and provide a relevant next action when one exists. |
| Error state | Explain the problem in user-facing language and provide recovery guidance where possible. Do not expose secrets or raw internal traces. |
| Dialog / confirmation | Use Core's shared overlay and button ordering. Make the consequence and affected target explicit. |
| Tooltips | Supplement, never replace, visible labels for important actions. |

### Interaction states

Every interactive component must have deliberate:
- Default / inactive state.
- Hover state where a pointer is available.
- Keyboard focus-visible state.
- Pressed / active state.
- Selected / expanded state where applicable.
- Disabled state that remains legible.
- Loading / busy state where an operation is asynchronous.

Do not make decorative containers appear clickable. Do not use hover as the only way to reveal essential information or actions. Preserve keyboard navigation and sensible tab order.

## 6. Layout and responsive behaviour

- Keep a consistent page frame: title and optional description first, primary page actions clearly grouped, then the page content.
- Align related controls and content to a shared layout grid.
- Prefer flexible/wrapping layouts over fixed widths that break at smaller window sizes.
- Avoid horizontal overflow for normal workflows.
- Long paths, IDs, URLs and technical output must wrap, truncate safely or provide an explicit copy/view affordance.
- On narrow layouts, move secondary actions into an appropriate overflow or stacked layout; never let them overlap titles or primary content.
- Scrollable content should retain comfortable gutters so scrollbars do not obscure card edges or controls.

## 7. Module author checklist

Every new module UI contribution must satisfy the following:

- [ ] Uses Core's module UI contract and supported semantic components.
- [ ] Does not define its own palette, typography scale, spacing scale, radii or global control styles.
- [ ] Uses shared primary, secondary and destructive action semantics.
- [ ] Uses shared status, loading, empty, error and confirmation patterns.
- [ ] Has clear page titles, section hierarchy and concise labels.
- [ ] Works at narrow window sizes and common display scaling.
- [ ] Supports keyboard navigation and visible focus.
- [ ] Does not rely on colour, hover or icons alone to convey essential meaning.
- [ ] Keeps game-specific styling limited to content that genuinely requires it; any branded accent treatment must remain compatible with the user's Core theme.
- [ ] Has been reviewed in both normal and constrained window sizes.
- [ ] Does not claim progress, success or cancellation states that the underlying operation cannot guarantee.

A module should be considered visually integrated only when its screens look and behave like part of Ferrum, not like an embedded third-party application.

## 8. Adding or changing shared components

When a module needs a reusable UI pattern:
1. Check whether Core already provides the component or a semantic equivalent.
2. If not, propose the component at the Core level, including its purpose, states, accessibility behaviour and data contract.
3. Add or extend the versioned module UI protocol if modules need to request it.
4. Implement the renderer and theme mapping in Core.
5. Update this document and any protocol documentation.
6. Migrate module usage to the shared component.

Do not add a one-off module implementation of a generally reusable Ferrum control simply to avoid extending Core.

## 9. Theme variants

Aurora dark is the initial target for the current refresh. The architecture should keep theme values central so additional variants can be added without module changes.

Future variants may include a light theme and alternative restrained accent presets. Theme variants must preserve the same semantic tokens, component hierarchy, contrast expectations and interaction states. A module must never assume that the application is dark or that a particular accent hue is active.

## 10. Implementation status

This document describes the target standard, not a claim that every item is already implemented.

The current UI refresh PR establishes an initial dark palette, rounded shared controls, spacing and typography refinements, and begins routing declarative module cards and primary buttons through Core styling. Full application-shell, dialog, settings, light-theme and module-screen coverage remains follow-up work.

As Core's shared component and module UI contracts mature, update this document with the actual supported semantic components and protocol version. Keep proposed/future capabilities clearly distinguished from implemented ones.

## 11. Change policy

This is a living design standard. Changes to shared tokens or components should be made centrally and should preserve compatibility for installed modules wherever possible. Breaking changes to the module UI protocol require explicit versioning, migration notes and a compatibility strategy.

When a design decision is not covered here, prefer the simplest accessible solution that reuses existing Core patterns. Add a rule here when a decision is likely to affect more than one screen or module.
