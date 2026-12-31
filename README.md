# Ferrum Launcher

Ferrum is a Rust desktop platform for game-specific launchers and mod-management tools. It is built around two independently versioned parts:

- **Ferrum Core** is the game-neutral desktop application and module host. It owns the application shell, module catalogue and lifecycle, protocol, permission review/enforcement, generic module UI renderer and shared platform services.
- **Game modules** provide game-specific screens, data, workflows and services. They are installed and versioned separately from Core.

The first-party Minecraft module and Mass Effect Legendary Edition module are distributed separately from Core. The Minecraft module includes the **Ferrum Modpack Engine (FME)**, a native modpack engine owned by that module.

**Production UI:** The default desktop application now launches **Aurora 2.0**, a native GPUI frontend. The former EGUI frontend is no longer part of the production binary. Aurora uses the shared Ferrum Core Rust facade for module inventory, module installation and permission review, settings, account operations, and native module-provided game workspaces. Backend workflows still require runtime verification on Bazzite; compilation alone is not proof that real provider installs, game launches or Mass Effect maintenance work end to end.

## Project status

| Component | Current version | Status |
|---|---:|---|
| Ferrum Core | 1.0.55 | Linux Vulkan; Aurora 2.0 is the production desktop frontend |
| Minecraft module | 0.1.33 | Experimental development module; Linux x86_64 package |
| FME CLI | Built with the Minecraft module | Native engine under active development; not yet a complete Packwiz-equivalent replacement |

The module and Core are built and released independently. A successful CI build verifies compilation and automated tests; it does not by itself establish complete end-to-end game installation or launch parity.

## Download and build status

### Linux

The active Core release target is **Linux Vulkan**. The AppImage and Flatpak workflows are maintained on the `Linux-Vulkan` branch. Both package the same Aurora-based production executable.

- [Ferrum Launcher releases](https://github.com/waddon1/Ferrum-Launcher/releases)
- [Core AppImage workflow](https://github.com/waddon1/Ferrum-Launcher/actions/workflows/modular-launcher-appimage.yml)
- [Flatpak workflow](https://github.com/waddon1/Ferrum-Launcher/actions/workflows/linux-flatpak.yml)

For an AppImage, download the Linux Vulkan asset from a successful workflow run or published release, then:

```sh
chmod +x ferrum-launcher-modular-linux-vulkan-x86_64.AppImage
./ferrum-launcher-modular-linux-vulkan-x86_64.AppImage
```

The Flatpak is distributed from the project's signed GitHub Pages OSTree repository; Flathub provides the shared Freedesktop runtime, not the Ferrum application. See [Flatpak packaging](packaging/flatpak/README.md) for installation and release setup.

Windows packaging is not currently an active release target. The earlier OpenGL Linux branch is not the current Linux release path.

### Minecraft module

The Minecraft module has its own build workflow on `module-repository`. It builds both `ferrum-minecraft-module` and the standalone `fme` CLI for Linux x86_64.

- [Minecraft module CI](https://github.com/waddon1/Ferrum-Launcher/actions/workflows/minecraft-module-ci.yml)
- [Minecraft module publishing workflow](https://github.com/waddon1/Ferrum-Launcher/actions/workflows/publish-minecraft-module.yml)

The CI artifact contains the two binaries. The manual publishing workflow currently packages the module executable and manifest for catalogue installation; it does not yet publish the FME CLI as a separate installable tool.

See [Minecraft module development](modules/minecraft/README.md) for build instructions and current packaging limitations.

## Architecture

```text
Ferrum Core
  ├── Aurora 2.0 native desktop shell and navigation
  ├── Module catalogue, installation and lifecycle
  ├── Versioned module protocol and generic UI renderer
  ├── Permission review and enforcement
  └── Shared host/platform services
        │
        ├── Minecraft module
        │     ├── Minecraft-specific UI and services
        │     ├── Accounts, instances and mod management
        │     └── FME (native manifests, providers, locks, CLI)
        │
        ├── Mass Effect module (planned)
        └── Fallout: New Vegas module (planned)
```

Modules communicate with Core through the versioned JSON-lines process protocol. Core validates module metadata and UI contributions and enforces declared permissions at the host boundary. Modules are separate executables; they are not dynamically loaded Rust libraries.

Read [Modular Architecture](docs/MODULAR_ARCHITECTURE.md) for the host/module design, [Ferrum UI Design System](docs/UI_DESIGN_SYSTEM.md) for the shared visual and interaction standards that all modules must follow, [Minecraft Module API](docs/MINECRAFT_MODULE_API.md) for the RPC contract, and [Core Extraction Tracker](docs/CORE_EXTRACTION_TRACKER.md) for remaining ownership and migration work.

## Minecraft and FME

FME is the native modpack engine inside the Minecraft module. It is not Packwiz and does not require the Packwiz executable. Packwiz support is retained as an interoperability/legacy project format while native FME capabilities are developed.

Current module capabilities include Minecraft instance discovery and management operations, Modrinth and CurseForge modpack discovery/installation paths, account and skin operations, Modpack Studio project operations, mod inventory and provider-specific mod management, and the FME CLI. Availability and completeness differ by workflow; consult the module docs and migration tracker rather than assuming every capability is feature-complete.

FME's intended model is provider-neutral:
- A native manifest records pack metadata, Minecraft target, loader and provider-qualified mod dependencies.
- Exact provider versions and resolved artifacts are recorded in a lockfile.
- Modrinth and CurseForge are providers; MRPack, CurseForge archives and Packwiz projects are import/export or compatibility formats.
- Mods can be pinned to exclude them from automatic update operations.
- Client and server distributions are part of the engine's design.

The native engine is still under development. In particular, complete MRPack and CurseForge import/export, full instance synchronization, comprehensive update-in-place behaviour, and all client/server workflows must not be assumed complete. See [FME status and commands](modules/minecraft/FME.md).

## Repository layout

- `src/` — Ferrum Core application, generic module host and production Aurora 2.0 frontend.
- `modules/minecraft/` — separate Minecraft module Cargo package, manifest and FME implementation.
- `docs/` — architecture, protocol, extraction and migration documentation.
- `src/aurora.rs` — production Aurora 2.0 GPUI frontend.
- `docs/AURORA_DESIGN_SYSTEM.md` and `docs/AURORA_VALIDATION.md` — Aurora design and runtime acceptance criteria.
- `packaging/flatpak/` — Flatpak manifest and release packaging.
- `.github/workflows/` — independent Core and Minecraft module build/release workflows.

## Build from source

Use stable Rust 1.100 or newer.

Build and test **Core** from the repository root:

```sh
cargo test --locked
cargo build --release --locked --bin ferrum-launcher
```

Build and test the **Minecraft module** separately:

```sh
cargo test --manifest-path modules/minecraft/Cargo.toml --all-targets
cargo build --release --manifest-path modules/minecraft/Cargo.toml --bins
```

The module is deliberately not compiled as a Core binary or dependency. Build outputs are kept separate.

## Security model

Core treats module metadata, catalogue content, module UI contributions and RPC payloads as untrusted input. Module permissions are declared in the module manifest and enforced by the host; installation and permission approval are explicit. Network downloads use HTTPS and integrity checks where the source provides hashes. Archive and filesystem operations validate paths and apply size limits.

Module package SHA-256 checksums protect against corruption or substitution relative to catalogue metadata; they do not independently authenticate the catalogue publisher. The catalogue-signature requirement remains relevant before unattended module updates are enabled.

For Minecraft, mods and modpacks are executable content. Install only content from sources you trust.
