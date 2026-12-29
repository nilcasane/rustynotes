//! Regenerate the Windows and catalog artwork with cargo run --example make_icon.
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg,
};
use std::fs;

fn render(svg: &usvg::Tree, size: u32) -> Vec<u8> {
    let mut image = Pixmap::new(size, size).unwrap();
    let scale = size as f32 / svg.size().width();
    resvg::render(
        svg,
        Transform::from_scale(scale, scale),
        &mut image.as_mut(),
    );
    if size <= 48 {
        bitmap_frame(&image)
    } else {
        image.encode_png().unwrap()
    }
}

// Keep tray sizes uncompressed so LoadImageW doesn't load the PNG codec.
// ICO stores bottom-up BGRA followed by a DWORD-aligned transparency mask.
fn bitmap_frame(image: &Pixmap) -> Vec<u8> {
    let size = image.width();
    let stride = size.div_ceil(32) as usize * 4;
    let mut mask = vec![0u8; stride * size as usize];
    let mut frame = Vec::new();
    for word in [
        40,
        size,
        size * 2,
        (32 << 16) | 1,
        0,
        size * size * 4,
        0,
        0,
        0,
        0,
    ] {
        frame.extend(word.to_le_bytes());
    }
    for (y, row) in image.pixels().rchunks_exact(size as usize).enumerate() {
        for (x, pixel) in row.iter().enumerate() {
            let c = pixel.demultiply();
            frame.extend([c.blue(), c.green(), c.red(), c.alpha()]);
            if c.alpha() == 0 {
                mask[y * stride + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    frame.extend(mask);
    frame
}

fn main() {
    let read = |path: &str| {
        usvg::Tree::from_data(
            &fs::read(path).unwrap(),
            &usvg::Options::default(),
            &usvg::Resolvers::default(),
        )
        .unwrap()
    };
    let normal = read("assets/rustynotes.svg");
    let small = read("assets/rustynotes-small.svg");
    let sizes = [16u32, 20, 24, 28, 32, 40, 48, 64, 96, 128, 256];
    // A zero dimension denotes 256px.
    let mut directory = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut frames = Vec::new();
    let start = 6 + 16 * sizes.len();
    for size in sizes {
        let frame = render(if size <= 32 { &small } else { &normal }, size);
        if size == 256 {
            fs::write("assets/rustynotes-256.png", &frame).unwrap();
        }
        directory.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        directory.extend((frame.len() as u32).to_le_bytes());
        directory.extend(((start + frames.len()) as u32).to_le_bytes());
        frames.extend(frame);
    }
    directory.extend(frames);
    fs::write("assets/rustynotes.ico", directory).unwrap();
}
