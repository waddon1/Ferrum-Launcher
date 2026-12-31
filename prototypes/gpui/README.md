# Aurora 2.0 — production frontend integration runner

Aurora 2.0 is now Ferrum's production native desktop interface. The production implementation lives in `src/aurora.rs` and is launched by the main `ferrum-launcher` binary. This small package remains only as a standalone integration runner for compiling the same production source against the Ferrum Core library.

## Design system

See [DESIGN_SYSTEM.md](DESIGN_SYSTEM.md) for Aurora 2.0's visual tokens, page contracts, interaction patterns, accessibility rules and production adoption gates. [MODULE_PERMISSIONS.md](MODULE_PERMISSIONS.md) defines the single install/update permission review and the module-host enforcement contract.

## Run

On Linux, install the GPUI native build dependencies for your distribution, then run:

```sh
cargo run --bin ferrum-launcher
```

To compile the standalone integration runner:

```sh
cargo check --manifest-path prototypes/gpui/Cargo.toml
```

The prototype uses the upstream Zed GPUI repository, with both GPUI and its platform crate pinned to the same exact commit. This avoids mixing mismatched crate releases while the framework is still pre-1.0. On Linux, Aurora sets `WGPU_BACKEND=vulkan` before GPUI initializes its renderer, so the prototype does not silently fall back to OpenGL; systems without a usable Vulkan adapter should fail rather than violate Ferrum's Vulkan-only Linux requirement.

## Production design

- Dark graphite surfaces with restrained Ferrum-red accents.
- Persistent navigation for Library, Discover, Downloads, game modules and Settings.
- Clear library hierarchy and game-module cards.
- Native task-oriented workflows for install, update, configure and launch.
- No webview and no changes to production runtime behavior.

The Downloads workspace streams package byte progress, supports per-install cancellation, and persists the newest 100 completed, updated, failed or cancelled module and Minecraft tasks locally so activity remains visible after restarting Aurora. The Library reads the live, validated installed-module inventory from Ferrum Core and includes a refresh action. Discover fetches the authoritative official catalogue through Core and displays validated module metadata and non-yanked published versions. Each published version now has a Review Install/Update action that asks Core to fetch and validate the exact release manifest before displaying the consent dialog. The dialog renders the complete permission list and reasons from that manifest, highlights permissions not present in the installed version, and displays the target version. Declining cancels without installing or granting anything; accepting calls Core's reviewed installer, which revalidates release metadata and the manifest, installs against that exact reviewed manifest, and persists version-scoped approvals with rollback if saving grants fails. Settings load and persist memory allocation, offline mode and the Bubblewrap sandbox preference through Core, with save errors shown in the UI. The Minecraft workspace loads the native module's validated declarative UI contribution through Ferrum Core and renders its Featured, Browse, Instances, Manage Content and Settings screens. All actions are dispatched through Core's declared-action validation and module permission checks. This connects Modrinth and CurseForge pack search, version selection and native installation; local MRPack/CurseForge ZIP import; native instance listing, Play, Stop, inspect, rename, duplicate, delete and launch settings; explicit modpack update preview/apply; and per-instance mod, resource-pack and shader-pack search, install, update, pin, enable, disable and remove actions. GPUI renders module progress frames (stage, byte and file counts) and refreshes module-declared data lists after actions. The Core host and GPUI progress path are implemented; the companion native-module progress emitter is in [Official-Ferrum-Modules PR #56](https://github.com/waddon1/Official-Ferrum-Modules/pull/56) and needs to be merged and released before an installed module can emit those live stages. Text, file and folder inputs are rendered, with system file/folder choosers and clickable project links. No external launcher runtime or daemon is used. Live provider sign-in, downloads, update transactions and gameplay still require end-to-end testing on Bazzite; CI wiring is not runtime proof. Mass Effect loads its module-provided workspace screens and dispatches declared actions through Core's permission-checked module client. The Aurora shell does not claim that an installation has been detected or updated merely because the workspace is connected; real Steam/Proton detection, LMP installation, component version state and update execution remain subject to module RPC implementation and Bazzite end-to-end validation. Aurora Library and Module Store cards now render official Minecraft and Mass Effect artwork through GPUI's native HTTP image loader, with loading and failure fallbacks. Artwork is presentation-only: network or image failures never block navigation, module discovery or game operations. The legacy Minecraft catalogue branch is intentionally not merged: the current Mass Effect module branch already publishes the combined official catalogue, while the legacy branch contains stale duplicate Minecraft metadata. Production adoption is complete at the source/entry-point level. Bazzite/Wayland, XWayland, Flatpak runtime, provider sign-in, downloads, update transactions, actual gameplay and Mass Effect installation/maintenance still require end-to-end validation.
