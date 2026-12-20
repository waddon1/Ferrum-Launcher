# Ferrum Modular Architecture

## Status

This document records the initial architecture direction for the `modular-architecture`
development branch. It is a design baseline, not a claim that the module system is
implemented. The Linux, Linux-Vulkan, and Windows release branches remain unchanged.

## Goals

- Make Ferrum Core useful with zero game modules installed.
- Move game-specific workflows into independently installable modules.
- Keep the existing Minecraft launcher working throughout the migration.
- Allow modules to be implemented in Rust or another language.
- Support Linux (including Bazzite) and Windows without coupling the protocol to a
  particular graphics backend or operating system.
- Make module installation, updates, permissions, and compatibility explicit.

## Non-goals for the first milestone

- Rewriting the existing Minecraft features.
- Loading arbitrary Rust dynamic libraries into the Ferrum process.
- Running third-party modules silently or granting unrestricted filesystem access.
- Implementing the Mass Effect module before the module contract is stable.

## Proposed component model

### Ferrum Core

Core owns application-wide capabilities:

- Application shell, navigation, theme, and global settings.
- Module discovery, installation, update, disable, and removal.
- Module catalogue and manifest validation.
- Version compatibility checks and protocol negotiation.
- Shared logging, diagnostics, and user-visible operation progress.
- A permission and consent boundary for module operations.

Core must start successfully when no modules are installed.

### Game modules

A game module owns game-specific behaviour and UI contributions, including game
detection, installation layouts, mod formats, launch/deployment operations, and
game-specific validation. The Minecraft module is the first migration target.
Mass Effect Legendary Edition Multiplayer is a later official module.

Modules are independently versioned executables, not Rust `.so`/DLL plugins. This
avoids Rust ABI instability and lets modules use their own dependency graph and
implementation language.

## Module process protocol

The initial transport should be JSON messages over standard input/output:

- One JSON object per line.
- Requests and responses carry protocol version, request ID, method, and structured
  parameters/results.
- Standard output is reserved for protocol messages; diagnostics go to standard
  error.
- The host handles process lifetime, cancellation, timeouts, and crash reporting.
- Unknown protocol versions and unsupported required capabilities fail closed.
- The protocol must define an initialization/handshake exchange before commands run.

The protocol should be specified independently of the GUI so it can be tested with
headless module processes. Avoid exposing internal Rust types as the public contract.

## Manifest and catalogue

Each installed module has a manifest containing at least:

- Stable reverse-domain module ID and display name.
- Module version and protocol compatibility range.
- Supported operating systems and CPU architectures.
- Executable entry point and package file inventory.
- SHA-256 hashes for downloaded package artifacts.
- Declared capabilities/permissions and a human-readable reason for each.
- Optional game identifiers and detection hints.

The catalogue index should be versioned and signed by the project maintainers.
Package hashes provide integrity checking; signatures establish publisher
authenticity. Do not treat a hash alone as proof of publisher identity.

Installation requires explicit user action and a clear permission summary. Updates
must be verified before activation, and the previous module version should be
retained until the new version passes its startup/handshake check.

## Permission model

Capabilities should be narrow and declared, for example:

- Read game installation metadata.
- Read or write within a selected game directory.
- Read or write within a Ferrum-managed data directory.
- Download files from declared network services.
- Launch a game process.

The host should request consent when a module needs a capability that has not already
been granted. A module is native executable code, so the permission model is a host
policy and transparency boundary, not a perfect operating-system sandbox. Strong
isolation would require platform-specific sandboxing and is a separate design task.

## Storage layout

Use platform-native application data locations. On Linux, the intended default is
under `$XDG_DATA_HOME/ferrum-launcher/` (falling back to
`~/.local/share/ferrum-launcher/`), with modules stored in a versioned structure
such as:

```text
modules/
  <module-id>/
    <version>/
      manifest.json
      module executable and assets
```

Configuration, cache, and state should use their corresponding XDG locations.
Windows should use the user's local application data directory. Existing Minecraft
data must not be moved or deleted as part of the initial architecture work; migration
requires an explicit, tested compatibility plan.

## Migration plan

1. **Baseline and boundaries** — map the current application modules, persistent
   data paths, background tasks, GUI state, and build/packaging assumptions.
2. **Core contracts** — add protocol and manifest types with unit tests. Keep them
   independent from Minecraft implementation details.
3. **Module host prototype** — launch a small test module, negotiate protocol
   compatibility, exchange requests, and handle errors/timeouts.
4. **Core shell integration** — add module discovery and an empty-state experience;
   do not remove or relocate Minecraft code yet.
5. **Minecraft extraction** — move game-specific services incrementally behind the
   module contract while preserving existing data and behaviour.
6. **Catalogue and lifecycle** — add signed index verification, installation,
   updates, rollback, disable, and uninstall.
7. **Mass Effect module** — integrate the native Rust LMP manager after the module
   contract is stable and tested.
8. **Third-party SDK** — publish protocol documentation, example module, and
   packaging/validation tooling.

## Branch and release policy

All work in this document's scope stays on `modular-architecture` until reviewed.
Do not merge this branch into `Linux`, `Linux-Vulkan`, or `Windows` until:

- Existing Minecraft GUI and CLI workflows pass regression tests.
- Linux OpenGL, Linux Vulkan, Flatpak, and Windows builds pass.
- Module protocol and manifest tests pass.
- Upgrade/migration tests confirm existing user data is preserved.
- A module-free Ferrum Core startup is tested.
- The module install/update/rollback lifecycle is tested with a local fixture.

Platform-specific graphics dependencies and lockfiles must remain branch-specific.
