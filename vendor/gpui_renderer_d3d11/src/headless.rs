// Modified for RustyNotes: omit upstream benchmark-only profiler.
use std::rc::Rc;

use anyhow::{Context, Result};
use gpui::{DevicePixels, PlatformAtlas, Scene, Size};
use windows::Win32::Graphics::Direct3D11::D3D11_REQ_TEXTURE2D_U_OR_V_DIMENSION;

use crate::FontRenderingParams;
use crate::directx_devices::DirectXDevices;
use crate::directx_renderer::D3D11Renderer;

/// Headless frames start from opaque black, like the Metal and wgpu headless renderers.
const CLEAR_COLOR: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// Renders scenes into an offscreen Direct3D 11 texture, with the same pipelines
/// that draw GPUI windows on Windows.
pub struct D3D11HeadlessRenderer {
    renderer: D3D11Renderer,
}

impl D3D11HeadlessRenderer {
    /// Creates a renderer on the first adapter that supports GPUI's feature level.
    /// Machines without a GPU get the WARP software adapter.
    pub fn new() -> Result<Self> {
        let devices = DirectXDevices::new().context("Creating DirectX devices")?;
        Self::with_devices(&devices)
    }

    fn with_devices(devices: &DirectXDevices) -> Result<Self> {
        let renderer = D3D11Renderer::new_offscreen(devices, headless_font_rendering_params())
            .context("Creating headless DirectX renderer")?;
        Ok(Self { renderer })
    }

    fn render(&mut self, scene: &Scene, size: Size<DevicePixels>) -> Result<()> {
        anyhow::ensure!(
            size.width.0 > 0
                && size.height.0 > 0
                && size.width.0 as u32 <= D3D11_REQ_TEXTURE2D_U_OR_V_DIMENSION
                && size.height.0 as u32 <= D3D11_REQ_TEXTURE2D_U_OR_V_DIMENSION,
            "invalid headless render target size: {size:?}"
        );
        self.renderer.try_resize(size)?;
        self.renderer.render(scene, CLEAR_COLOR)?;
        self.renderer.check_device()
    }

    #[cfg(test)]
    fn render_target(&self) -> Option<windows::Win32::Graphics::Direct3D11::ID3D11Texture2D> {
        self.renderer.render_target()
    }
}

/// Fixed text rendering parameters, so output doesn't depend on the machine's
/// ClearType settings. These match the wgpu renderer's defaults.
fn headless_font_rendering_params() -> FontRenderingParams {
    FontRenderingParams {
        gamma_ratios: gpui::get_gamma_correction_ratios(1.8),
        grayscale_enhanced_contrast: 1.0,
        subpixel_enhanced_contrast: 0.5,
        is_bgr: false,
    }
}

impl gpui::PlatformHeadlessRenderer for D3D11HeadlessRenderer {
    fn render_scene_to_image(
        &mut self,
        scene: &Scene,
        size: Size<DevicePixels>,
    ) -> Result<gpui::BgraImage> {
        self.render(scene, size)?;
        self.renderer
            .read_render_target(gpui::WindowBackgroundAppearance::Opaque)
    }

    fn render_scene(&mut self, scene: &Scene, size: Size<DevicePixels>) -> Result<()> {
        self.render(scene, size)?;
        // Submit the frame without waiting for it, like presenting a window would.
        self.renderer.flush();
        Ok(())
    }

    fn sprite_atlas(&self) -> Rc<dyn PlatformAtlas> {
        self.renderer.sprite_atlas()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::PlatformHeadlessRenderer;
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    use windows::core::{GUID, IUnknown, Interface};

    fn device_size(width: i32, height: i32) -> Size<DevicePixels> {
        Size {
            width: DevicePixels(width),
            height: DevicePixels(height),
        }
    }

    fn solid_quad(x: f32, y: f32, width: f32, height: f32, color: gpui::Hsla) -> gpui::Quad {
        use gpui::{BorderStyle, Bounds, ContentMask, Corners, Edges, Point, Quad};

        let bounds = Bounds {
            origin: Point {
                x: x.into(),
                y: y.into(),
            },
            size: Size {
                width: width.into(),
                height: height.into(),
            },
        };
        Quad {
            order: 0,
            border_style: BorderStyle::Solid,
            bounds,
            content_mask: ContentMask { bounds },
            background: color.into(),
            border_color: color,
            corner_radii: Corners::default(),
            border_widths: Edges::default(),
        }
    }

    #[test]
    fn clipped_and_translucent_quads_follow_scene_order_after_resize() -> Result<()> {
        let devices = DirectXDevices::create(true)?;
        let mut renderer = D3D11HeadlessRenderer::with_devices(&devices)?;
        let mut scene = Scene::default();
        scene.insert_primitive(solid_quad(0.0, 0.0, 32.0, 32.0, gpui::red()));
        let mut blue = gpui::blue();
        blue.a = 0.5;
        scene.insert_primitive(solid_quad(4.0, 0.0, 28.0, 32.0, blue));
        let mut top = solid_quad(12.0, 0.0, 20.0, 32.0, gpui::green());
        top.content_mask.bounds.size.width = 8.0.into();
        scene.insert_primitive(top);
        scene.finish();

        for side in [32, 48, 32] {
            let image = renderer.render_scene_to_image(&scene, device_size(side, side))?;
            let row = &image.pixels()[8 * side as usize..];
            assert_eq!(row[2], [0, 0, 255, 255]);
            // gpui::green() has 25% lightness.
            assert_eq!(row[16], [0, 128, 0, 255]);
            for pixel in [row[8], row[24]] {
                assert!((126..=129).contains(&pixel[0]), "{pixel:?}");
                assert!((126..=129).contains(&pixel[2]), "{pixel:?}");
                assert_eq!(pixel[1], 0);
                assert_eq!(pixel[3], 255);
            }
        }
        Ok(())
    }

    #[test]
    fn a_scene_is_drawn_on_the_software_rasterizer() -> Result<()> {
        let devices = DirectXDevices::create(true)?;
        anyhow::ensure!(devices.software);
        let mut renderer = D3D11HeadlessRenderer::with_devices(&devices)?;

        let mut scene = Scene::default();
        scene.insert_primitive(solid_quad(0.0, 0.0, 16.0, 16.0, gpui::red()));
        scene.finish();
        let image = renderer.render_scene_to_image(&scene, device_size(16, 16))?;
        // BGRA: the quad is red, not the clear color.
        let pixel = image.pixels()[8 * 16 + 8];
        anyhow::ensure!(
            pixel[2] > 200 && pixel[1] < 50 && pixel[0] < 50,
            "pixel {pixel:?}"
        );
        Ok(())
    }

    #[test]
    fn renderer_restores_rasterizer_after_another_renderer_drops() -> Result<()> {
        let devices = DirectXDevices::new()?;
        let mut renderer =
            D3D11Renderer::new_offscreen(&devices, headless_font_rendering_params())?;
        let mut other = D3D11Renderer::new_offscreen(&devices, headless_font_rendering_params())?;
        let scene = Scene::default();
        renderer.render(&scene, CLEAR_COLOR)?;
        // SAFETY: both renderers share this live immediate context on the test thread.
        let rasterizer = || unsafe { devices.device_context.RSGetState() };
        let expected = rasterizer().expect("first frame should bind a rasterizer");

        other.render(&scene, CLEAR_COLOR)?;
        drop(other);
        assert!(rasterizer().is_err(), "expected the default rasterizer");

        renderer.render(&scene, CLEAR_COLOR)?;
        assert_eq!(
            rasterizer().expect("next frame should rebind the rasterizer"),
            expected
        );
        Ok(())
    }

    #[test]
    fn dropping_a_renderer_destroys_its_target_view_without_another_frame() -> Result<()> {
        const MARKER: GUID = GUID::from_u128(0x6d0f4b0e_39d5_4a53_9d0c_0b7f0f6a3920);

        let devices = DirectXDevices::new()?;
        let mut renderer =
            D3D11Renderer::new_offscreen(&devices, headless_font_rendering_params())?;
        renderer.render(&Scene::default(), CLEAR_COLOR)?;

        // The view holds a reference to its private data until D3D11 destroys it.
        // SAFETY: the call has no preconditions.
        let marker: IUnknown = unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }?.cast()?;
        let reference_count = || {
            let reference = std::mem::ManuallyDrop::new(marker.clone());
            // SAFETY: this releases the reference that `clone` just added.
            unsafe { (Interface::vtable(&*reference).Release)(Interface::as_raw(&*reference)) }
        };
        let unmarked = reference_count();
        // SAFETY: the slice provides one output slot and the view retains the marker.
        unsafe {
            let mut targets = [None];
            devices
                .device_context
                .OMGetRenderTargets(Some(&mut targets), None);
            let [target] = targets;
            let target = target.expect("render should bind a target view");
            target.SetPrivateDataInterface(&MARKER, &marker)?;
        }
        assert!(reference_count() > unmarked);

        drop(renderer);
        assert_eq!(reference_count(), unmarked);
        Ok(())
    }

    #[test]
    fn headless_renderer_reuses_target_for_same_size() -> Result<()> {
        let mut renderer = D3D11HeadlessRenderer::new()?;

        renderer.render_scene(&Scene::default(), device_size(16, 16))?;
        let first = renderer.render_target();
        assert!(first.is_some());

        renderer.render_scene(&Scene::default(), device_size(16, 16))?;
        assert_eq!(renderer.render_target(), first);

        renderer.render_scene(&Scene::default(), device_size(16, 17))?;
        assert_ne!(renderer.render_target(), first);
        Ok(())
    }

    #[test]
    fn a_surface_past_the_direct3d_limit_stays_at_the_limit() -> Result<()> {
        let mut renderer = D3D11HeadlessRenderer::new()?;

        // (`render_scene` refuses such a size; a window's resize goes straight to `try_resize`)
        renderer.renderer.try_resize(device_size(20000, 16))?;
        let mut desc = windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC::default();
        unsafe {
            renderer
                .render_target()
                .expect("a target")
                .GetDesc(&mut desc)
        };
        assert_eq!((desc.Width, desc.Height), (16384, 16));
        Ok(())
    }
}
