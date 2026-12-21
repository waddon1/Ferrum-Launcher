# Minecraft module

This directory contains the independently buildable Minecraft module package, including its executable, Ferrum module manifest, and Minecraft-specific implementation.

## Build and test

From the repository root:

```sh
cargo test --manifest-path modules/minecraft/Cargo.toml
cargo build --release --manifest-path modules/minecraft/Cargo.toml --bin ferrum-minecraft-module
```

The package is separate from Ferrum Launcher Core. It is installed and hosted by Ferrum through the module system; it is not compiled into the launcher executable.

## Publishing

Use the manual **Publish Minecraft module development package** workflow on the `module-repository` branch. The workflow builds the Linux x86_64 package, generates release metadata and SHA-256, and publishes immutable release assets. Do not advertise a version in `repository.json` until its release assets have been verified.

This is an experimental development package, not a stable release. The current workflow publishes Linux x86_64 only.
