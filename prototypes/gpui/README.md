# Aurora 2.0 — Ferrum's GPUI interface

Aurora 2.0 is Ferrum's next-generation native desktop interface, currently developed as a GPUI frontend alongside the production egui interface. It now links to Ferrum Core through a renderer-neutral Rust library facade for validated installed-module discovery. It does not yet replace the production interface or connect every install, update, launch, account and storage workflow.

## Design system

See [DESIGN_SYSTEM.md](DESIGN_SYSTEM.md) for Aurora 2.0's visual tokens, page contracts, interaction patterns, accessibility rules and production adoption gates. [MODULE_PERMISSIONS.md](MODULE_PERMISSIONS.md) defines the single install/update permission review and the module-host enforcement contract.

## Run

On Linux, install the GPUI native build dependencies for your distribution, then run:

```sh
cargo run --manifest-path prototypes/gpui/Cargo.toml
```

The prototype uses the upstream Zed GPUI repository, with both GPUI and its platform crate pinned to the same exact commit. This avoids mixing mismatched crate releases while the framework is still pre-1.0. On Linux, Aurora sets `WGPU_BACKEND=vulkan` before GPUI initializes its renderer, so the prototype does not silently fall back to OpenGL; systems without a usable Vulkan adapter should fail rather than violate Ferrum's Vulkan-only Linux requirement.

## Prototype goals

- Dark graphite surfaces with restrained Ferrum-red accents.
- Persistent navigation for Library, Discover, Downloads, game modules and Settings.
- Clear library hierarchy and game-module cards.
- A task-oriented visual foundation for later install, update, configure and launch dialogs.
- No webview and no changes to production runtime behavior.

The Downloads workspace streams package byte progress, supports per-install cancellation, and persists the newest 100 completed, updated, failed or cancelled module and Minecraft tasks locally so activity remains visible after restarting Aurora. The Library reads the live, validated installed-module inventory from Ferrum Core and includes a refresh action. Discover fetches the authoritative official catalogue through Core and displays validated module metadata and non-yanked published versions. Each published version now has a Review Install/Update action that asks Core to fetch and validate the exact release manifest before displaying the consent dialog. The dialog renders the complete permission list and reasons from that manifest, highlights permissions not present in the installed version, and displays the target version. Declining cancels without installing or granting anything; accepting calls Core's reviewed installer, which revalidates release metadata and the manifest, installs against that exact reviewed manifest, and persists version-scoped approvals with rollback if saving grants fails. Settings load and persist memory allocation, offline mode and the Bubblewrap sandbox preference through Core, with save errors shown in the UI. The Minecraft workspace loads the native module's validated declarative UI contribution through Ferrum Core and renders its Featured, Browse, Instances, Manage Content and Settings screens. All actions are dispatched through Core's declared-action validation and module permission checks. This connects Modrinth and CurseForge pack search, version selection and native installation; local MRPack/CurseForge ZIP import; native instance listing, Play, Stop, inspect, rename, duplicate, delete and launch settings; explicit modpack update preview/apply; and per-instance mod, resource-pack and shader-pack search, install, update, pin, enable, disable and remove actions. GPUI renders module progress frames (stage, byte and file counts) and refreshes module-declared data lists after actions. The Core host and GPUI progress path are implemented; the companion native-module progress emitter is in [Official-Ferrum-Modules PR #56](https://github.com/waddon1/Official-Ferrum-Modules/pull/56) and needs to be merged and released before an installed module can emit those live stages. Text, file and folder inputs are rendered, with system file/folder choosers and clickable project links. No external launcher runtime or daemon is used. Live provider sign-in, downloads, update transactions and gameplay still require end-to-end testing on Bazzite; CI wiring is not runtime proof. Mass Effect performs a read-only `module.ui.describe` handshake through Core's permission-checked module client and displays the module-reported workspace screens; detection, installation and component updates remain outstanding. Aurora Library and Module Store cards now render official Minecraft and Mass Effect artwork through GPUI's native HTTP image loader, with loading and failure fallbacks. Artwork is presentation-only: network or image failures never block navigation, module discovery or game operations. The legacy Minecraft catalogue branch is intentionally not merged: the current Mass Effect module branch already publishes the combined official catalogue, while the legacy branch contains stale duplicate Minecraft metadata. Before production adoption, validate GPUI on Bazzite/Wayland, XWayland, Flatpak and Windows, then connect and regression-test all remaining workflows.
