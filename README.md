# Ferrum Minecraft Module Repository

This branch contains the **Minecraft module and its temporary module catalogue**. It is not the Ferrum Launcher Core application.

## Contents

- `modules/minecraft/` — independently buildable Minecraft module, manifest, shared FME Rust library and CLI.
- `repository.json` — catalogue consumed by Ferrum Core.
- `schemas/` — catalogue and release metadata schemas.
- `.github/workflows/minecraft-module-ci.yml` — module and FME test/build workflow.
- `.github/workflows/publish-minecraft-module.yml` — manual module packaging and catalogue publication workflow.
- `docs/` — module API, architecture extraction and migration documentation.

## Current module version

The Minecraft module is **0.1.40**. It builds two binaries:

- `ferrum-minecraft-module` — module process installed and hosted by Ferrum Core.
- `fme` — standalone Ferrum Modpack Engine CLI.

FME is part of the Minecraft module. Its manifest, resolver, archive and MRPack implementation are now exposed through one package library consumed by both the hosted module process and CLI. This is not yet Ferrum Core's FME Base: no Minecraft FME code has moved into Core. Packwiz remains available for legacy project compatibility; native FME uses its own manifest and lockfile formats.

## Build and test

From the repository root:

```sh
cargo test --manifest-path modules/minecraft/Cargo.toml --all-targets
cargo build --release --manifest-path modules/minecraft/Cargo.toml --bins
```

The module CI workflow builds both binaries for Linux x86_64. The last recorded passing run was for 0.1.33. This verifies automated tests and compilation on that runner, not complete end-to-end Minecraft installation, launch or server operation.

## Publishing

The manual publishing workflow builds and packages `ferrum-minecraft-module`, publishes its manifest and release metadata, and updates the temporary catalogue in this branch. It currently targets Linux x86_64 and does **not** publish the `fme` CLI as a separate installable asset; use the CI artifact for the CLI during development.

Do not advertise a module version in `repository.json` until its release assets have been published and verified.

## Relationship to Ferrum Launcher

Ferrum Core is maintained separately on the `Linux-Vulkan` branch. Core provides the desktop application, module manager, process host, generic UI renderer, permission enforcement and shared platform services. This branch provides the Minecraft-specific module that Core can install.

The module is experimental. The presence of a handler or a successful build does not mean the corresponding end-to-end user workflow is complete. See [Minecraft module development](modules/minecraft/README.md) and [FME implementation status](modules/minecraft/FME.md).

A future standalone module-catalogue repository may be created separately. Until then, this branch is the temporary home for the Minecraft module and its catalogue.
