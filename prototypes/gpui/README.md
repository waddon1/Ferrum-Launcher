# Ferrum GPUI prototype

This is an isolated GPUI shell prototype. It does not replace the production egui interface or change Ferrum's module protocol, installation engines, account handling, or data storage.

## Run

On Linux, install the GPUI native build dependencies for your distribution, then run:

```sh
cargo run --manifest-path prototypes/gpui/Cargo.toml
```

The prototype uses the community-maintained GPUI CE package pair so the app can be built as a standalone crate. GPUI CE tracks the upstream GPUI design and APIs but is a separate pre-1.0 distribution; dependency versions must be kept paired.

## Prototype goals

- Dark graphite surfaces with restrained Ferrum-red accents.
- Persistent navigation for Library, Discover, Downloads, game modules and Settings.
- Clear library hierarchy and game-module cards.
- A task-oriented visual foundation for later install, update, configure and launch dialogs.
- No webview and no changes to production runtime behavior.

This is a visual/interaction prototype only. Game cards currently use placeholder artwork and do not invoke real module operations. Before production integration, validate GPUI on Bazzite/Wayland, XWayland, Flatpak and Windows, then connect its views to the existing Rust core through the current module host interfaces.
