use std::{env, fs, io, path::PathBuf};

fn sample(horizontal: f32, vertical: f32) -> Option<[u8; 3]> {
    let corner = |value: f32| (value.abs() - 16.0).max(0.0);
    if corner(horizontal).hypot(corner(vertical)) > 15.0 {
        return None;
    }
    let axis = (horizontal - vertical) * std::f32::consts::FRAC_1_SQRT_2;
    let cross = (horizontal + vertical) * std::f32::consts::FRAC_1_SQRT_2;
    let tip = if axis * cross > 0.0 { 3.0 } else { 7.0 };
    let link = if axis.abs() < tip {
        (tip - axis.abs()).hypot(cross.abs() - 9.5)
    } else {
        ((axis.abs() - 15.0).max(0.0).hypot(cross) - 9.5).abs()
    };
    if link < 2.8 {
        return Some([255, 255, 255]);
    }
    if (axis.abs() - 11.0).max(0.0).hypot(cross) < 2.6 {
        return Some([113, 255, 219]);
    }
    let shade = (vertical + 31.0) / 62.0;
    Some(
        [
            39.0 - 18.0 * shade,
            91.0 - 27.0 * shade,
            238.0 - 19.0 * shade,
        ]
        .map(|part| part.round() as u8),
    )
}

fn render(size: usize) -> Vec<u8> {
    let coordinate =
        |pixel, offset| (pixel as f32 + (offset as f32 + 0.5) / 4.0) * 64.0 / size as f32 - 32.0;
    let mut rgba = Vec::with_capacity(size * size * 4);
    for row in 0..size {
        for column in 0..size {
            let mut rgb = [0u16; 3];
            let mut covered = 0u16;
            for sample_row in 0..4 {
                for sample_col in 0..4 {
                    if let Some(color) =
                        sample(coordinate(column, sample_col), coordinate(row, sample_row))
                    {
                        for (sum, channel) in rgb.iter_mut().zip(color) {
                            *sum += u16::from(channel);
                        }
                        covered += 1;
                    }
                }
            }
            rgba.extend(rgb.map(|sum| (sum / covered.max(1)) as u8));
            rgba.push(((covered * 255 + 8) / 16) as u8);
        }
    }
    rgba
}

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let sizes = [16usize, 24, 32, 48, 64, 128, 256];
    let mut directory = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = Vec::new();
    for size in sizes {
        let pixels = render(size);
        if size == 64 {
            fs::write(output.join("portlink.rgba"), &pixels)?;
        }
        let start = images.len();
        let width = size as u32;
        for field in [40, width, width * 2, (32 << 16) | 1, 0, 0, 0, 0, 0, 0] {
            images.extend(field.to_le_bytes());
        }
        for row in pixels.chunks_exact(size * 4).rev() {
            for pixel in row.chunks_exact(4) {
                images.extend([pixel[2], pixel[1], pixel[0], pixel[3]]);
            }
        }
        images.resize(images.len() + size.div_ceil(32) * 4 * size, 0);
        directory.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        directory.extend(((images.len() - start) as u32).to_le_bytes());
        directory.extend(((6 + 16 * sizes.len() + start) as u32).to_le_bytes());
    }
    directory.extend(images);
    let icon = output.join("portlink.ico");
    fs::write(&icon, directory)?;
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set("ProductName", "PortLink")
            .set("FileDescription", "PortLink")
            .set_icon(icon.to_str().unwrap())
            .compile()?;
    }
    Ok(())
}
