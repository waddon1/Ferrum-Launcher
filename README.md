# Waddon1's Modpack Launcher

Cross-platform Minecraft launcher for Modrinth modpacks (`.mrpack`), Minecraft 1.20.1 and newer, with Microsoft account login.
Run it with no arguments for the GUI, or use the command line.

## Windows 11

The Windows branch builds a 64-bit Windows 11 executable. Download the `waddon1-launcher-windows-x86_64.zip` release, extract it, and run `waddon1-launcher.exe`. The launcher stores its data in `%LOCALAPPDATA%\Waddon1Launcher` and downloads the matching Eclipse Temurin Java runtime automatically when a pack is launched.

Microsoft sign-in asks the operating system to open the default browser (without private/incognito flags). If your browser still opens a private window, change its own startup/default-profile setting; that behavior is controlled by the browser or desktop association, not by this launcher.

## Linux (including Bazzite / Steam Deck)

The Linux branch builds an x86-64 AppImage with GitHub Actions. Download the `waddon1-launcher-linux-x86_64-AppImage` artifact, make it executable (`chmod +x`), and run it. The AppImage is intended for mainstream x86-64 desktop Linux distributions; Steam Deck's Game Mode may require adding it as a non-Steam game.

## Building from source

Install the stable Rust toolchain, then run `cargo build --release --locked`. On Windows the executable is written to `target\release\waddon1-launcher.exe`; on Linux it is `target/release/waddon1-launcher`. The `Windows` branch has a Windows executable/ZIP workflow, while the `Linux` branch has a Linux AppImage workflow. Each workflow runs on pushes and pull requests to its own branch and can also be started manually.

## GUI
The sidebar switches between **Featured**, **Library**, **Browse** and **Account & Settings**. The status bar at the
bottom shows what is happening, with a progress bar and a "Show log" toggle (it opens by itself on errors).
Drag a `.mrpack` file onto the window to install it, or use **Install from file...** (Library) / **Choose file...**
(Browse) to pick one with your desktop's file chooser. The Windows build uses the native Windows file picker; you can also drag a `.mrpack` file onto the window.
The accent colour (green, orange, yellow, blue or purple) is under Account & Settings > Appearance.
- **Featured**: Technical Electrical, Quantum Freedom, Waddon1's Performance Modpack and Hellminers. Each card
  has a version picker (pack version, Minecraft version and loader) and a one-click Install.
- **Library**: your installed modpacks. Play, open the folder, delete, open a pack's **Mods** or its **Settings** (both below). On every start the launcher checks
  Modrinth for newer versions of your packs; when one exists the tab shows the count, the pack shows
  "Update available" and an **Update** button appears next to Play. "Check for updates" re-checks on demand.
- **Browse**: search Modrinth and install, or paste a slug / modrinth.com link / path to a `.mrpack`.
  You can also drag a `.mrpack` file onto the window.
- **Account & Settings**: Microsoft sign-in, offline mode, appearance, and memory.
- Pack logos appear in Featured, Library and Browse. They are downloaded once from Modrinth and cached in
  `~/.local/share/waddon1-launcher/icons`.
- The bottom panel shows progress and the game's log output.

## Command line
    waddon1-launcher login
    waddon1-launcher featured
    waddon1-launcher search "fabulously optimized"
    waddon1-launcher install fabulously-optimized [--name mypack] [--version 1.4.0]
    waddon1-launcher launch mypack [--memory 6G] [--offline --username Steve] [--dry-run]
    waddon1-launcher update [name]                     # list updates, or update one instance
    waddon1-launcher list | whoami | logout | remove <name>

On Windows 11, launcher data lives in `%LOCALAPPDATA%\Waddon1Launcher` (override with `WADDON1_LAUNCHER_DIR`).

## Microsoft login
The launcher has an Azure application (client) ID built in, so just press **Sign in with Microsoft** (or run
`waddon1-launcher login`). A code and a link appear; open the link, enter the code, and approve.

If sign-in fails inside the launcher, the message names the step that failed (Microsoft, Xbox Live, Minecraft) and
shows the server's explanation; **Show log** contains the full detail.

## Mods
Click **Mods** on a pack in the Library:
- **Installed**: every mod in the pack, with its name and version (read from the jar, and matched to Modrinth for the
  proper name and logo when online). Untick a mod to disable it, tick it again to enable it. A filter box, an
  *Enable all* button and an *Open folder* button are at the top. Each mod is tagged **From pack** or **Added by you**;
  only mods you added can be removed.
- **Add mods**: search Modrinth for mods that work with this pack's Minecraft version and loader (Quilt packs also see
  Fabric mods). Press **Add** and the mod is downloaded together with every mod it *requires*, which are resolved
  automatically. Mods already in the pack are marked, and nothing is installed if a requirement can't be met for your
  version. Each file is checked against Modrinth's hash.

Disabling renames the file to `<name>.jar.disabled`, the same convention other launchers use. Close the game before
changing mods. Pack updates leave your added mods alone, keep a pack mod disabled if the pack's file is unchanged,
and clean up a `.disabled` file if the pack drops that mod.


## Modpack Studio

Modpack Studio implements Packwiz project handling directly in Rust. It does **not** invoke the Go Packwiz CLI and does not require a separate `packwiz` executable or `PACKWIZ_BIN`.

- Reads and writes standard `pack.toml`, `index.toml` and `.pw.toml` metadata, including custom index paths, all Packwiz-standard hashes (SHA-256, SHA-512, SHA-1, MD5 and CurseForge Murmur2), aliases and preserve flags.
- Refreshes and validates project indexes natively, and supports `.packwizignore` glob patterns, recursive wildcards and negated rules.
- Search Modrinth and add compatible projects, including recursively resolved required dependencies. Optional dependencies are not added automatically.
- Search CurseForge and add compatible files, including required dependencies. Browse compatible releases and select a specific version.
- Pin mods to exclude them from **Update unpinned mods**; manually changing a pinned mod's version does not remove its pin.
- **Export .mrpack** creates a Modrinth-compatible archive. CurseForge files are downloaded and embedded under the appropriate overrides directory only when CurseForge permits third-party distribution. Modrinth and direct-download entries retain their normal .mrpack download metadata.
- **Export CurseForge ZIP** creates a CurseForge manifest with project/file IDs and bundles supported non-CurseForge files and local project content as overrides.
- The CurseForge API key can be saved from Modpack Studio into the operating system's secure credential store (Linux Secret Service / Windows Credential Manager). The environment variable `WADDON1_CURSEFORGE_API_KEY` takes precedence when set. A GitHub Actions repository secret is only available to workflows; it is not automatically available to an installed desktop application.
- Projects created by the earlier Studio prototype are migrated from `waddon1-studio.json` into native Packwiz CurseForge metafiles when refreshed or exported.

**Compatibility scope:** this is a native implementation of the Packwiz project/index features used by Modpack Studio, not yet a complete replacement for every Packwiz CLI command. Advanced Packwiz operations and less common metadata/hash formats still require compatibility testing against real projects. Keep a backup before editing an existing project with this development implementation.

## Per-modpack settings
Click **Settings** on a pack in the Library (or use `waddon1-launcher config <pack>`) to set, for that pack only:
- **Java**: pick a detected install (managed or system) or type a path, and press *Test this Java*. Empty means the
  managed runtime that matches the Minecraft version.
- **Memory**: max heap and an optional initial heap (`-Xms`). Otherwise the global default from Account & Settings applies.
- **JVM arguments**: extra flags such as GC options or `-Dproperty=value`. They are added after the launcher's own, so
  they can override them (for example `-Xmx`).
- **Game arguments**: passed to Minecraft itself, for example `--quickPlayMultiplayer play.example.com`.

Arguments use shell-style quoting (`--name "two words"`) but are never run through a shell. Packs with overrides show
small badges (RAM, Custom Java, Custom arguments) in the Library. Settings survive pack updates.

    waddon1-launcher config MyPack --memory 6G --jvm-args "-XX:+UseG1GC" --game-args "--width 1920"
    waddon1-launcher config MyPack            # show the current settings
    waddon1-launcher config MyPack --reset    # back to defaults

## How updates work
- An update stays on the instance's Minecraft version and loader, so worlds are never moved to a new game version.
  Newer-Minecraft releases of a pack are installed as a separate instance instead.
- Release users are only offered releases; beta/alpha users are offered newer betas/alphas too.
- Mods the new pack version dropped are removed, new and changed mods are downloaded, and the loader is upgraded
  if the pack needs a newer build.
- Your data is kept: worlds, screenshots, `options.txt`, `servers.dat`, and any config file you edited. Config
  files you did not touch are updated to the new pack's version.
- Instances installed before update support are linked automatically when the pack title and version number
  match a Modrinth modpack exactly; otherwise they simply show no update.

## Notes
- Minecraft 1.20.1 and newer; older packs are rejected up front. Without a chosen version, `install` picks the
  newest pack version that fits. The year-based 26.x versions are offered but untested.
- Loaders: Fabric, Quilt (profile JSON), Forge, NeoForge (official installer run headless).
- Downloads a matching Temurin JRE per Minecraft version.
- Build from source with Rust 1.100 or newer: `cargo build --release --locked`.

## Security
- Built with Rust 1.100.1 (edition 2024) against the latest release of every dependency. `cargo audit` reported no
  known vulnerabilities when this was built (430 crates, RustSec database of 1,626 advisories, 2026-12-07). Advisories
  are published daily, so re-check any time with `cargo audit` and `cargo update`.
- No `unsafe` code in the launcher itself (`#![forbid(unsafe_code)]`); clippy is clean with `-D warnings`.
- HTTPS only, with timeouts. Downloads have size limits, and Minecraft files, libraries, mods and modpacks are
  checked against their published hashes. The Java runtime's sha256 is taken from Adoptium's API, so a tampered
  download is rejected.
- Modpack archives are treated as hostile: paths cannot escape the instance folder, downloads are limited to the
  hosts the .mrpack spec allows, and oversized or zip-bomb style archives are refused. Pack icons are fetched
  only from Modrinth's CDN, with a size cap and decoder memory limits.
- Your Microsoft tokens are stored in `account.json` (owner-only permissions, written atomically). They never
  appear in logs or in `--dry-run` output.
- The binary is position-independent with full RELRO and a non-executable stack.

**What this cannot do:** a mod is a program. Installing a modpack means running its authors' code with your
user's permissions. Only install packs you trust. For extra protection, turn on the **sandbox**
(Account & Settings, or `launch --sandbox`; requires `bubblewrap`, which ships with Flatpak systems such as
Bazzite). The game then sees a read-only system, an empty home directory, and can write only to its own instance
folder (plus a private natives folder, which Minecraft 26+ unpacks libraries into), while keeping network, GPU, display and
audio. It is experimental: it is off by default, and if it
causes problems (for example no sound on an unusual setup) just switch it off.

## Project layout
    src/main.rs          command-line entry point and command dispatch
    src/gui/mod.rs       app state, event handling and background actions
    src/gui/theme.rs     colours, accent themes, reusable widgets
    src/gui/icons.rs     pack icon cache (disk cache, off-thread decoding)
    src/gui/browser.rs   opening links in the default browser
    src/gui/pages.rs     Featured, Library, Browse, Account & Settings, sidebar
    src/gui/windows.rs   per-pack Mods and Settings windows
    src/modrinth/mod.rs  Modrinth API, version selection, featured packs, update checks
    src/modrinth/pack.rs reading .mrpack files, installing and updating packs
    src/mods.rs          listing, enabling/disabling, searching and adding mods
    src/mojang.rs        Minecraft client, libraries and assets
    src/loaders.rs       Fabric, Quilt, Forge, NeoForge
    src/launch.rs        building and running the game command
    src/args.rs          memory sizes and shell-style argument parsing
    src/sandbox.rs       optional bubblewrap sandbox
    src/auth.rs          Microsoft / Xbox / Minecraft sign-in
    src/util.rs          HTTPS client, streaming verified downloads, hashing, safe paths
    src/java.rs, instance.rs, settings.rs, events.rs

Checks used for releases: `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo audit`.

