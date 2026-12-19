# Flatpak builds

The Linux Vulkan build can also be distributed as a Flatpak directly from GitHub Releases. Flathub is used only as the source of the shared Freedesktop runtime and SDK; the launcher itself is not published on Flathub.

## Install a downloaded bundle

Make sure the Flathub remote is configured:

```sh
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
```

Then install the downloaded bundle:

```sh
flatpak install --user ./waddon1-modpack-launcher-x86_64.flatpak
```

Launch it from the desktop application menu or with:

```sh
flatpak run io.github.waddon1.ModpackLauncher
```

Updates are delivered through Flatpak. After a new GitHub release is published, update with:

```sh
flatpak update io.github.waddon1.ModpackLauncher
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

The GitHub Actions workflow performs these steps for pushes to `Linux-Vulkan`, and attaches the resulting bundle to published GitHub releases.
