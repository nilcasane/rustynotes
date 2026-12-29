# RustyNotes Direct3D 11 renderer

This directory is a modified copy of [rf-gpui at 53f1ec8](https://github.com/gelenmedya/rf-gpui/tree/53f1ec86814bedabd8a926401a0db8a3b95e85cd/crates/gpui_renderer_d3d11), licensed under [Apache-2.0](LICENSE-APACHE). The workspace root patches only this crate. Keep the revision in both manifests synchronized when updating GPUI.

- Use two flip buffers for both presentation paths, including resizes.
- Draw quads in GPUI scene order alongside the other primitives. This removes a full-window depth surface and the opaque prepass. Overlapping opaque layers may now shade covered pixels.
- Start each atlas format at 256 × 256 and grow with 512 × 512 pages. Images larger than 256 pixels in either dimension use their own textures.
- Create shader pairs and instance buffers on first use for each primitive type. Replacing the device discards those caches.
- Keep offscreen rendering tests and omit the upstream benchmark profiler. Build shaders from the local HLSL using the Windows SDK.

Run `cargo test --locked -p gpui_renderer_d3d11` on Windows. The software rasterizer tests cover atlas growth, clipping, blending, ordering and resizing. The full suite also exercises device changes. Compare release builds with `./scripts/measure-windows.ps1 -Extended -Baseline path\to\previous\rustynotes.exe` from the workspace root.

## Upstream overview

The Direct3D 11 renderer for [GPUI](https://gpui.rs) draws scenes for the
[Windows backend](https://crates.io/crates/gpui_platform_windows). It manages
graphics devices, textures and the atlas used to draw sprites.

Windows applications get this renderer through
[gpui_platform](https://crates.io/crates/gpui_platform). No separate renderer
dependency is needed.

[API reference](https://docs.rs/gpui_renderer_d3d11)
