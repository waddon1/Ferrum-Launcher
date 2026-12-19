# Flatpak builds

The Linux Vulkan build is distributed as a Flatpak from GitHub. Flathub supplies the shared Freedesktop runtime and SDK; the launcher itself is hosted in this project's GitHub Pages Flatpak repository, not published on Flathub.

## Release publishing setup

The release workflow builds the app, signs an OSTree repository, generates a matching `.flatpakref`, attaches both the standalone `.flatpak` bundle and the `.flatpakref` to the GitHub Release, and deploys the signed repository to GitHub Pages.

### 1. Create a persistent signing key

Use a dedicated GPG key for this Flatpak repository. Keep the private key secure and do not commit it to the repository. For example, create a signing-only key in a secure local environment:

```sh
gpg --batch --pinentry-mode loopback --passphrase "" --quick-generate-key "Waddon1 Flatpak Repository" ed25519 sign 0
gpg --armor --export-secret-keys "Waddon1 Flatpak Repository" > flatpak-signing-private.asc
```

Add the complete contents of `flatpak-signing-private.asc` as a GitHub Actions repository secret named `FLATPAK_GPG_PRIVATE_KEY`. Delete the exported private-key file securely after adding the secret. Do not publish or share it. Keep the same key for future releases so existing installations continue to trust repository updates.

### 2. Enable GitHub Pages

In repository **Settings → Pages**, set **Build and deployment → Source** to **GitHub Actions**. The workflow deploys the repository only when a GitHub Release is published.

Repository URL: `https://waddon1.github.io/Waddon1-s-Modpack-Launcher/repo/`

### 3. Publish a release

After the signing secret and Pages source are configured, publish a GitHub Release from a commit on `Linux-Vulkan`. The workflow builds the Flatpak and standalone bundle, signs the OSTree repository, generates a `.flatpakref` containing the repository URL, Flathub runtime source and public signing key, attaches both files to the release, and deploys the repository to GitHub Pages.

The release workflow deliberately fails if the signing secret is missing. It does not silently publish an unsigned repository.

## Install using the Flatpak reference

After a release has successfully deployed the repository, install from the downloaded release asset:

```sh
flatpak install --user ./io.github.waddon1.ModpackLauncher.flatpakref
```

Or install directly from the hosted reference:

```sh
flatpak install --user https://waddon1.github.io/Waddon1-s-Modpack-Launcher/io.github.waddon1.ModpackLauncher.flatpakref
```

Launch with `flatpak run io.github.waddon1.ModpackLauncher`. Updates arrive through `flatpak update --user io.github.waddon1.ModpackLauncher`.

## Standalone bundle

The `.flatpak` bundle remains available as a fallback:

```sh
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --user ./waddon1-modpack-launcher-x86_64.flatpak
```

## Sandbox access

The Flatpak uses the desktop file chooser portal for user-selected files. It does not request unrestricted access to the home directory. Network access is enabled for modpack services and downloads; graphics access is provided through the standard Flatpak DRI/Vulkan integration. Secret Service access is used for saved credentials.

The Flatpak stores its application data in its own per-app data directory. It does not silently take over data from a separately installed AppImage or native build.

## Build locally

From the repository root, install Flatpak, flatpak-builder, Python 3, and the Python packages `aiohttp` and `tomlkit`. Then generate the offline Cargo sources and build:

```sh
git clone https://github.com/flatpak/flatpak-builder-tools.git /tmp/flatpak-builder-tools
git -C /tmp/flatpak-builder-tools checkout 9d86d336a39b9af38b86f114b6ce5820fe260f91
cargo generate-lockfile
python3 /tmp/flatpak-builder-tools/cargo/flatpak-cargo-generator.py Cargo.lock -o packaging/flatpak/cargo-sources.json
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --user flathub org.freedesktop.Platform//26.08 org.freedesktop.Sdk//26.08 org.freedesktop.Sdk.Extension.rust-stable//26.08
flatpak-builder --force-clean --default-branch=stable --repo=repo build-dir packaging/flatpak/io.github.waddon1.ModpackLauncher.yml
flatpak build-bundle repo waddon1-modpack-launcher-x86_64.flatpak io.github.waddon1.ModpackLauncher stable --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo
```
