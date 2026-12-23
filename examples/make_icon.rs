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
    image.encode_png().unwrap()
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
    // Windows 11 accepts PNG-compressed ICO frames. A zero dimension denotes 256px.
    let mut directory = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut frames = Vec::new();
    let start = 6 + 16 * sizes.len();
    for size in sizes {
        let png = render(if size <= 32 { &small } else { &normal }, size);
        if size == 256 {
            fs::write("assets/rustynotes-256.png", &png).unwrap();
        }
        directory.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        directory.extend((png.len() as u32).to_le_bytes());
        directory.extend(((start + frames.len()) as u32).to_le_bytes());
        frames.extend(png);
    }
    directory.extend(frames);
    fs::write("assets/rustynotes.ico", directory).unwrap();
}
