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
user approves, declines, or the code expires. The module now implements that
polling and verifies both Java entitlement and profile separately.

Official references:
- Microsoft device-code flow: https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-device-code
- Minecraft application approval guidance: https://aka.ms/mce-reviewappid
