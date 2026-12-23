use std::{env, fs, path::PathBuf};

// Rasterize the folded note mark at the sizes Windows uses in the tray and taskbar.
fn icon() -> Vec<u8> {
    let mut bytes = vec![0, 0, 1, 0, 5, 0];
    let mut images = Vec::new();
    for size in [16u32, 24, 32, 48, 64] {
        let mut bmp = Vec::new();
        for n in [40, size, size * 2, 0x200001, 0, size * size * 4, 0, 0, 0, 0] {
            bmp.extend(n.to_le_bytes());
        }
        for y in (0..size).rev() {
            for x in 0..size {
                let mut count = 0u32;
                let mut ink = 0u32;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let u = (x * 4 + sx) as f32 * 6.0 / size as f32;
                        let v = (y * 4 + sy) as f32 * 6.0 / size as f32;
                        let r = (u - 12.).abs() - 6.;
                        let t = (v - 12.).abs() - 7.;
                        if r.max(0.).powi(2) + t.max(0.).powi(2) <= 16. && u + v <= 38. {
                            count += 1;
                            if ((7.0..17.0).contains(&u) && (7.0..9.0).contains(&v))
                                || ((7.0..14.0).contains(&u) && (12.0..14.0).contains(&v))
                                || (u >= 15. && v >= 16.)
                            {
                                ink += 1
                            }
                        }
                    }
                }
                for c in [92, 191, 255] {
                    bmp.push(((c * (count - ink) + 32 * ink) / count.max(1)) as u8)
                }
                bmp.push((255 * count / 16) as u8)
            }
        }
        bmp.resize(bmp.len() + (size * size.div_ceil(32) * 4) as usize, 0);
        bytes.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        bytes.extend((bmp.len() as u32).to_le_bytes());
        bytes.extend((86 + images.len() as u32).to_le_bytes());
        images.extend(bmp)
    }
    bytes.extend(images);
    bytes
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let ico = dir.join("rustynotes.ico");
    fs::write(&ico, icon()).unwrap();
    let rc = dir.join("rustynotes.rc");
    fs::write(
        &rc,
        format!(
            "1 ICON \"{}\"\n",
            ico.display().to_string().replace('\\', "/")
        ),
    )
    .unwrap();
    embed_resource::compile(rc, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
