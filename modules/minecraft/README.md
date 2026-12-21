# Minecraft module

The Minecraft module is a separate Cargo package and independently versioned Ferrum module. It owns Minecraft-specific functionality and integrates with Ferrum Core through the versioned JSON-lines module process protocol.

Current package version: **0.1.33**.

The package builds two binaries:

- `ferrum-minecraft-module` — the executable installed and launched by Ferrum Core.
- `fme` — the standalone Ferrum Modpack Engine command-line interface.

FME is part of this module. It is not a Core dependency, separate module, or Packwiz wrapper. The module package now exposes a shared Rust library consumed by both the hosted module process and the standalone CLI; this is an internal Minecraft-package boundary, not yet Ferrum Core's FME Base. Packwiz remains an optional compatibility format while the native FME engine is developed.

See [FME architecture](FME.md) for the shared-library boundary and the planned separation between Minecraft FME and a future game-neutral Core FME Base.

## Build and test

Run from the repository root:

```sh
cargo test --manifest-path modules/minecraft/Cargo.toml --all-targets
cargo build --release --manifest-path modules/minecraft/Cargo.toml --bins
```

The CI workflow runs these tests and builds both binaries for Linux x86_64. Its artifact contains both executables. The latest 0.1.33 CI run passed; this verifies the automated Linux build and tests, not every end-to-end game workflow.

## Branches and workflows

- `module-repository` is the active development branch for the Minecraft module and FME.
- [Minecraft module and FME CI](../../.github/workflows/minecraft-module-ci.yml) runs on relevant pushes/PRs to that branch and can be started manually.
- [Publish Minecraft module development package](../../.github/workflows/publish-minecraft-module.yml) is a manual workflow. Its version input must match `modules/minecraft/module.json`.

The publishing workflow builds and packages `ferrum-minecraft-module`, publishes the manifest and release metadata, and updates the temporary catalogue on `module-repository`. It currently targets Linux x86_64 only. It does **not** package the `fme` CLI binary as a separately installable release asset; use the CI artifact for the CLI during development.

## Compatibility and permissions

The module manifest declares its protocol compatibility, Core minimum version, supported target and required permissions. The current published target is Linux x86_64. Core reviews permissions and enforces them at the RPC boundary.

Package SHA-256 metadata verifies the archive against the catalogue entry. It does not authenticate the catalogue publisher. See [Modular Architecture](../../docs/MODULAR_ARCHITECTURE.md), [Minecraft Module API](../../docs/MINECRAFT_MODULE_API.md), and [Core Extraction Tracker](../../docs/CORE_EXTRACTION_TRACKER.md).

## Microsoft account authentication

The Minecraft module uses Microsoft's consumer-account device-code flow and then
exchanges the Microsoft token through Xbox Live, XSTS and Minecraft Services.
The OAuth application ID is public configuration, not a client secret.

For release builds, set the GitHub Actions repository variable
`FERRUM_MSA_CLIENT_ID` to an application registration owned by Ferrum's
publisher. The application must support personal Microsoft accounts and public
client/device-code flows, and its Minecraft Services API access must be approved.
The module accepts the same variable at compile time for local builds. Never
substitute another launcher's application ID.

Microsoft's device-code flow requires polling at the returned interval until the
user approves, declines, or the code expires. The module implements that polling
and verifies Java entitlement and profile separately.

Official references:
- Microsoft device-code flow: https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-device-code
- Minecraft application approval guidance: https://aka.ms/mce-reviewappid

## Related documentation

- [FME architecture, CLI and implementation status](FME.md)
- [Minecraft module API](../../docs/MINECRAFT_MODULE_API.md)
- [Modpack Studio migration status](../../docs/MINECRAFT_MODPACK_STUDIO_MIGRATION.md)
- [Studio UI plan](../../docs/MINECRAFT_STUDIO_UI_PLAN.md)
