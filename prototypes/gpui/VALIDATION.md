# GPUI prototype validation

## Automated
- [ ] `cargo check --manifest-path prototypes/gpui/Cargo.toml` on Linux.
- [ ] Keep GPUI and gpui_platform pinned to the same upstream revision.

## Desktop runtime
- [ ] Bazzite with native Wayland session.
- [ ] Bazzite under XWayland.
- [ ] Verify HiDPI scaling, resize behavior, keyboard focus and scrolling.
- [ ] Verify Vulkan-capable GPU and software-rendering fallback behavior.
- [ ] Check memory use, idle CPU use, startup time and animation smoothness.

## Packaging and platform coverage
- [ ] Flatpak permissions and runtime dependencies.
- [ ] AppImage packaging.
- [ ] Windows build and window/input behavior.

## Integration gate
Do not replace the production egui shell until the prototype has passed the desktop checks and the existing module host, account, installation and update flows have been connected and regression-tested.
