# Aurora 2.0 — Ferrum's GPUI interface

Aurora 2.0 is Ferrum's next-generation native desktop interface, built as an isolated GPUI prototype. It does not replace the production egui interface or change Ferrum's module protocol, installation engines, account handling, or data storage.

## Design system

See [DESIGN_SYSTEM.md](DESIGN_SYSTEM.md) for Aurora 2.0's visual tokens, page contracts, interaction patterns, accessibility rules and production adoption gates. [MODULE_PERMISSIONS.md](MODULE_PERMISSIONS.md) defines the single install/update permission review and the module-host enforcement contract.

## Run

On Linux, install the GPUI native build dependencies for your distribution, then run:

```sh
cargo run --manifest-path prototypes/gpui/Cargo.toml
```

The prototype uses the upstream Zed GPUI repository, with both GPUI and its platform crate pinned to the same exact commit. This avoids mixing mismatched crate releases while the framework is still pre-1.0.

## Prototype goals

- Dark graphite surfaces with restrained Ferrum-red accents.
- Persistent navigation for Library, Discover, Downloads, game modules and Settings.
- Clear library hierarchy and game-module cards.
- A task-oriented visual foundation for later install, update, configure and launch dialogs.
- No webview and no changes to production runtime behavior.

This is a visual/interaction prototype only. Game cards currently use placeholder artwork and do not invoke real module operations. Before production integration, validate GPUI on Bazzite/Wayland, XWayland, Flatpak and Windows, then connect its views to the existing Rust core through the current module host interfaces.
