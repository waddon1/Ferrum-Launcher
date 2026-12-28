# Aurora 2.0 validation

## Automated
- [ ] `cargo check --manifest-path prototypes/gpui/Cargo.toml` on Linux.
- [ ] Keep GPUI and gpui_platform pinned to the same upstream revision.

## Desktop runtime
- [ ] Bazzite with native Wayland session.
- [ ] Bazzite under XWayland.
- [ ] Verify HiDPI scaling, resize behavior, keyboard focus and scrolling.
- [ ] Resize through narrow and wide window sizes; confirm game cards and workspace panels wrap without horizontal clipping.
- [ ] Toggle the sidebar repeatedly during its transition; confirm the spring reverses smoothly without snapping.
- [ ] Confirm navigation labels fade into compact identifiers while the sidebar width changes.
- [ ] Confirm the FERRUM wordmark and tagline fade and contract cleanly without clipping.
- [ ] Enable reduced motion and confirm the sidebar reaches its target without animated movement.
- [ ] Confirm the actual GPUI rendering backend on Linux; GPU acceleration alone does not prove Vulkan is used.
- [ ] Enforce Ferrum's Vulkan-only Linux requirement before production adoption; reject an OpenGL backend rather than silently falling back to it.
- [ ] Measure software-rendering behavior separately, without treating it as proof of Vulkan compliance.
- [ ] Check memory use, idle CPU use, startup time and animation smoothness.

## Packaging and platform coverage
- [ ] Flatpak permissions and runtime dependencies.
- [ ] AppImage packaging.
- [ ] Windows build and window/input behavior.

## Integration gate
Do not replace the production egui shell until the prototype has passed the desktop checks and the existing module host, account, installation and update flows have been connected and regression-tested.
