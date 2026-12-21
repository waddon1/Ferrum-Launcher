# Ferrum Minecraft Module Repository

This branch contains the **Minecraft module and its module catalogue only**. It is not the Ferrum Launcher application.

## Contents

- `modules/minecraft/` — independently buildable Minecraft module source, manifest and package metadata.
- `repository.json` — catalogue consumed by Ferrum Launcher.
- `schemas/` — catalogue and release metadata schemas.
- `.github/workflows/publish-minecraft-module.yml` — manual workflow for building and packaging the Minecraft module.
- `docs/` — Minecraft module API and migration documentation.

## Build and test the module

From the repository root:

```sh
cargo test --manifest-path modules/minecraft/Cargo.toml
cargo build --release --manifest-path modules/minecraft/Cargo.toml --bin ferrum-minecraft-module
```

The module is a separate Cargo package. It is not the Ferrum Launcher executable and does not contain Ferrum Core.

## Publishing

The manual GitHub Actions workflow builds the Linux x86_64 module, packages its executable and manifest, calculates SHA-256 metadata, and publishes release assets. Catalogue entries should only be updated after the corresponding release assets have been successfully published and verified.

## Relationship to Ferrum Launcher

Ferrum Launcher Core is maintained separately on the launcher's own development branches. Core provides the desktop application, module manager, module host, permissions and shared services. This branch provides the Minecraft-specific module that Core can install.

A future standalone module-catalogue repository can be created separately. Until then, this branch is the temporary home for the Minecraft module and its catalogue.
