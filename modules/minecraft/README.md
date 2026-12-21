# Minecraft module development package

This directory contains the independently buildable Minecraft module package and its installable Ferrum module manifest. The package owns its executable, Packwiz engine and Modrinth .mrpack validation code. It is intentionally marked as an experimental development build.

The module is a separate Cargo package. Build and test it with:

```sh
cargo test --manifest-path modules/minecraft/Cargo.toml
cargo build --release --manifest-path modules/minecraft/Cargo.toml --bin ferrum-minecraft-module
```

The launcher Core does not compile this executable as one of its own feature-gated binaries.

## Publishing the proof of concept

1. Run **Publish Minecraft module development package** from GitHub Actions on
   the `modular-architecture` branch.
2. Keep the initial version at `0.1.0` unless that release tag already exists.
3. The workflow builds the Linux x86_64 module, packages the executable and
   manifest, calculates SHA-256, and publishes immutable release assets.
4. It then updates the temporary official catalogue on the
   `module-repository` branch.
5. In Ferrum, refresh the Modules catalogue, review the Minecraft module,
   approve the requested permissions, install, and enable it.

This is a proof of concept, not a stable release. The module currently exposes
only Linux x86_64. Windows and ARM64 packages are not published by this workflow.

The workflow is manual and does not re-enable automatic builds. It also does not
publish to a separate `Ferrum-Modules` repository; that repository does not yet
exist, so the existing temporary catalogue branch remains authoritative.

## Scope and security

The module requests access only to module data, network access, and explicitly
approved stored credentials. Permission approvals are scoped to the exact module
version. SHA-256 verifies package integrity against the catalogue metadata; it
does not authenticate the publisher. Catalogue signatures remain a separate
security requirement before unattended updates are enabled.
