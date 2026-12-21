# Ferrum Launcher

Ferrum is a cross-platform, modular game-modding platform built with Rust. The Ferrum
Core application provides the desktop UI, module catalogue, module lifecycle,
permissions and shared host services. Game-specific functionality is delivered by
independently installable modules.

The Minecraft module is the first planned full game module. Mass Effect Legendary
Edition Multiplayer (LMP) and additional game-modding modules are planned. Core is
designed to run without any game modules installed; it is not intended to contain
game-specific launcher or mod-management features.

**Architecture status:** migration is in progress. Some existing Minecraft features
are still in the Core application while they are being moved into the Minecraft module.
The intended final architecture is strict: game-specific code, UI, data and workflows
belong to their respective modules.

## Module repository

The official module catalogue and its JSON schemas are maintained in this branch:

- `repository.json` — catalogue consumed by Ferrum Core.
- `schemas/repository.schema.json` — catalogue schema.
- `schemas/module-release.schema.json` — per-version release metadata schema.

The catalogue is intentionally kept separate from the Minecraft module implementation.
Do not advertise a module build until its immutable release assets and SHA-256 metadata
have been published and verified. The existing catalogue entries are retained during
this integration; release metadata must be updated as part of a verified publication,
not simply because the development package version changes.

## Getting the launcher

### Windows

Download `Ferrum-Launcher-Windows-x86_64.zip`, extract it, and run `ferrum-launcher.exe`. The launcher keeps its files in `%LOCALAPPDATA%\\FerrumLauncher` and downloads the right Eclipse Temurin Java runtime when you first launch a pack that needs it.

### Linux

The `Linux` branch produces the OpenGL AppImage; `Linux-Vulkan` produces the Vulkan AppImage. Download the build for your graphics backend from the GitHub Releases page, make it executable, then run it. The standard Linux release is named `ferrum-launcher-linux-x86_64.AppImage`; the Vulkan release is named `ferrum-launcher-linux-vulkan-x86_64.AppImage`.

This includes desktop Linux distributions such as Bazzite. On Steam Deck, you may want to add the AppImage to Steam as a non-Steam game to use it in Game Mode.

### Flatpak (Linux Vulkan)

The Linux Vulkan build is available as a Flatpak from GitHub Releases. Download `io.github.waddon1.FerrumLauncher.flatpakref` from the [latest GitHub release](https://github.com/waddon1/Ferrum-Launcher/releases) and open it with your software installer, or run:

```bash
flatpak install --user ./io.github.waddon1.FerrumLauncher.flatpakref
```

The reference installs the launcher from the project's signed GitHub-hosted Flatpak repository. Flathub supplies the shared Freedesktop runtime and SDK only; the launcher itself is not published on Flathub. Updates arrive through:

```bash
flatpak update --user io.github.waddon1.FerrumLauncher
```

A standalone `.flatpak` bundle is also attached to each release as an alternative. See [Flatpak packaging and release setup](packaging/flatpak/README.md) for repository signing and GitHub Pages configuration.

## What it can do

The desktop app is split into four main areas:

- **Featured** – install one of the featured packs. Choose the pack version, Minecraft version and loader before installing.
- **Library** – launch, update, open or remove your installed instances. You can also open an instance’s Mods and Settings windows.
- **Browse** – search Modrinth, install a pack, or install from a Modrinth link, slug or local `.mrpack` file. You can also drag a file onto the window.
- **Account & Settings** – sign in with Microsoft, use offline mode, and change appearance and memory settings.

The status area at the bottom shows download and install progress. Open **Show log** for more detail; it opens automatically when something goes wrong. Pack artwork is cached locally after it has been downloaded.

### Managing mods

Open **Mods** from an instance in the Library to see its installed mods. You can search the list, disable or re-enable a mod, and open the mods folder. Mods that came with the pack are marked separately from ones you added yourself; only your own additions can be removed from this window.

The **Add mods** view searches Modrinth for projects compatible with the instance’s Minecraft version and loader. Required dependencies are added automatically, and the launcher checks downloaded files against their published hashes. Optional dependencies are left for you to choose.

Close Minecraft before changing the mod list. Disabling a mod renames its file to `.jar.disabled`. Pack updates keep your own added mods and preserve disabled pack mods when the underlying file has not changed.

### Update previews and rollback

When an update is available, choose **Update** in the Library to review the installed and available pack versions before proceeding. The launcher creates a complete restore-point ZIP before applying an update and retains the five newest restore points per instance. If an update causes problems, run:

```bash
ferrum-launcher rollback "mypack"
```

This restores the newest pre-update snapshot, including the instance metadata, mods, worlds and configuration. The current instance directory is moved aside during restoration and put back if the restore cannot be installed.

The Mods window also reports obvious local conflict candidates, including duplicate enabled mod names and identical mod files. These checks are intentionally conservative and do not claim to detect every loader-level incompatibility.

### Per-instance settings

Each instance has its own settings for:

- **Java** – use a detected system installation or choose a custom path. If left blank, the launcher uses its managed runtime.
- **Memory** – set the maximum heap and, optionally, the initial heap.
- **JVM arguments** – add flags such as garbage-collector options or system properties.
- **Game arguments** – pass options directly to Minecraft.

These settings are kept when the pack is updated. You can edit them in the GUI or with `ferrum-launcher config`.

## Modpack Studio

Modpack Studio is for working on modpacks rather than playing them. It handles Packwiz projects in Rust; it does not shell out to the Go Packwiz CLI and does not need a separate `packwiz` executable.

It can:

- Read and write the usual `pack.toml`, `index.toml` and `.pw.toml` files, including custom index paths, aliases, preserve flags and Packwiz hash formats (SHA-256, SHA-512, SHA-1, MD5 and CurseForge Murmur2).
- Refresh and validate a project index, with support for `.packwizignore` patterns, recursive wildcards and negated rules.
- Search Modrinth and CurseForge, add compatible mods and resolve required dependencies.
- Browse available releases and choose a specific mod version.
- Pin mods so **Update unpinned mods** leaves them alone. You can still change a pinned mod’s version manually; changing it does not remove the pin.
- Export a Modrinth `.mrpack` or a CurseForge ZIP.

There is an important difference between the two export formats:

- **Modrinth `.mrpack`:** CurseForge files are downloaded and included in the archive when the project allows third-party distribution. They are placed in the relevant overrides folder. Modrinth and direct-download entries keep their normal `.mrpack` download metadata.
- **CurseForge ZIP:** CurseForge mods are listed by project and file ID in the manifest. Supported non-CurseForge downloads and local project files are included in the overrides folder.

A CurseForge API key can be saved from Modpack Studio in your operating system’s credential store (Secret Service on Linux or Credential Manager on Windows). The `WADDON1_CURSEFORGE_API_KEY` environment variable takes priority if it is set. A key saved as a GitHub Actions secret is only available to the workflow; it is not automatically installed on your computer.

Projects made with the earlier Studio prototype are migrated to native Packwiz CurseForge metadata when they are refreshed or exported.

**A note on compatibility:** this is an ongoing Rust implementation of the Packwiz project and index features used by Modpack Studio, not a drop-in replacement for every Packwiz CLI command. Less common metadata and advanced Packwiz workflows still need testing against real projects. Back up an existing project before opening it in Modpack Studio.

## Command line

The GUI is the usual way to use the launcher, but the main actions are also available from a terminal:

```bash
ferrum-launcher login
ferrum-launcher featured
ferrum-launcher search "fabulously optimized"
ferrum-launcher install fabulously-optimized --name mypack --version 1.4.0
ferrum-launcher launch mypack --memory 6G
ferrum-launcher update
ferrum-launcher rollback mypack
ferrum-launcher list
ferrum-launcher whoami
ferrum-launcher logout
ferrum-launcher remove mypack
```

For offline play, you can use `--offline --username Steve` when launching. Add `--dry-run` to inspect the launch command without starting the game. Run `ferrum-launcher --help` for the available commands and options.

On Windows, launcher data is stored in `%LOCALAPPDATA%\\FerrumLauncher`. Set `WADDON1_LAUNCHER_DIR` to use a different location.

## Microsoft sign-in

The launcher includes its Microsoft application client ID, so there is no client ID to configure. Choose **Sign in with Microsoft** in the app, or run `ferrum-launcher login`. The launcher displays a code and a link; open the link in your browser, enter the code and approve the sign-in.

If authentication fails, the error identifies which stage failed (Microsoft, Xbox Live or Minecraft). The full details are available in **Show log**.

## Updates and keeping your data

When an update is available, the launcher keeps the instance on its existing Minecraft version and loader. A pack release for a newer Minecraft version should be installed as a separate instance instead.

During an update, changed and new pack files are downloaded, removed pack mods are cleaned up, and the loader is updated if needed. Your worlds, screenshots, `options.txt`, `servers.dat` and edited configuration files are kept. Configuration files you have not changed can be updated with the pack.

Release installations are offered release versions. If you installed a beta or alpha, newer versions from that channel can be offered too. Older instances may be linked to a Modrinth pack automatically when the title and version match.

## Building from source

You’ll need the stable Rust toolchain (Rust 1.100 or newer). Build the launcher with:

```bash
cargo build --release --locked
```

The executable is written to `target/release/ferrum-launcher` on Linux and `target\\release\\ferrum-launcher.exe` on Windows.

The `Linux` branch builds the Linux AppImage, `Linux-Vulkan` is the separate Linux Vulkan variant, and `Windows` builds the Windows executable and ZIP. Their GitHub Actions workflows run on pushes and pull requests to the matching branch and can also be started manually.

## Security

The launcher uses HTTPS for network requests, applies download size limits and timeouts, and checks downloaded Minecraft files, libraries, mods and modpacks against published hashes where available. Modpack archives are treated as untrusted input: unsafe paths and oversized archives are rejected.

**Post-quantum transport security:** outbound HTTPS uses Rustls with AWS-LC and prefers the hybrid X25519 + ML-KEM-768 (FIPS 203) TLS 1.3 key exchange. If a server does not support the hybrid group, the connection can fall back to a classical TLS key exchange so Microsoft sign-in and downloads remain compatible. That fallback is encrypted but is not post-quantum secure. The launcher cannot make a remote server support post-quantum TLS, and TLS server authentication still relies on today's certificate infrastructure.

**Local account protection:** Microsoft refresh and Minecraft access tokens are encrypted before being written to `account.json`, using AES-256-GCM with a fresh random nonce for each save. The 256-bit encryption key is kept in the operating system credential store (Secret Service on Linux or Credential Manager on Windows), not beside the encrypted file. Existing plaintext `account.json` files are migrated automatically on successful read. If the credential-store key is removed or the operating-system profile is lost, the encrypted account file cannot be recovered; sign in again. The CurseForge API key continues to be stored in the operating system credential store.

AES-256-GCM is a symmetric algorithm with a strong post-quantum security margin; the account-file encryption key is random and is not exchanged over a network. The security of the operating-system credential store itself remains dependent on the operating system and its configuration. Tokens are not printed in logs or dry-run output.

There is also an optional launch sandbox. On Linux, it uses `bubblewrap` (available on systems such as Bazzite) to give the game a restricted view of the filesystem. The game can write to its instance directory while the rest of the system is read-only and the home directory is hidden. Network, graphics, display and audio access remain available. The sandbox is experimental and disabled by default; turn it off if it causes issues with your setup.

Remember that Minecraft mods are code. Only install modpacks and mods from sources you trust.

## Checks

The project’s CI workflows run the Rust tests and security audit, and build the relevant platform target. You can run the main checks locally with:

```bash
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
cargo audit
```

## Module catalogue hosting and publication

The static module catalogue is defined by `repository.json` and validated against
`schemas/repository.schema.json`. Each module version points to immutable release
metadata validated against `schemas/module-release.schema.json`. Module archives
must be built first, hashed after packaging, and published as immutable release
assets before a catalogue entry is updated. SHA-256 checks detect asset substitution
relative to the catalogue; catalogue authenticity additionally requires a trusted
signature mechanism before unattended updates are enabled.

The repository starter-template guidance and publication rules are retained in this
branch alongside the launcher and module implementation. See the catalogue schemas
and release workflow for the exact data contracts.
