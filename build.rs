use std::{env, fs, path::PathBuf, process::Command};

const ICON_SIZES: [u8; 7] = [16, 20, 24, 32, 40, 48, 64];

// Origami crane silhouette in a 24×24 view box. Each polygon is one fold.
const CRANE: &[&[(f32, f32)]] = &[
    &[(2.5, 10.0), (9.0, 13.0), (7.5, 16.5)], // tail
    &[(6.0, 3.0), (14.0, 11.5), (11.5, 15.5), (8.0, 12.0)], // raised wing
    &[(8.5, 14.0), (14.0, 11.0), (17.0, 13.0), (12.0, 19.5)], // body
    &[
        (12.0, 16.0),
        (17.5, 6.0),
        (19.5, 5.0),
        (22.0, 7.0),
        (19.3, 7.1),
        (17.0, 13.5),
    ], // neck and bill
];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    let resource = out.join("he-ime-brand.res");
    fs::write(&resource, icon_resources()).expect("write crane icon resources");
    let link_input = if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        resource
    } else {
        let object = out.join("he-ime-brand.o");
        let status = Command::new(env::var_os("WINDRES").unwrap_or_else(|| "windres".into()))
            .args(["-J", "res", "-O", "coff", "-i"])
            .arg(&resource)
            .arg("-o")
            .arg(&object)
            .status()
            .expect("run the target's GNU resource compiler (set WINDRES if necessary)");
        assert!(status.success(), "compile crane icon resources");
        object
    };
    println!("cargo:rustc-cdylib-link-arg={}", link_input.display());
}

fn icon_resources() -> Vec<u8> {
    const RT_ICON: u16 = 3;
    const RT_GROUP_ICON: u16 = 14;
    let mut out = Vec::new();
    write_resource(&mut out, 0, 0, &[]); // Null .res signature header.
    let mut group = vec![0, 0, 1, 0]; // Reserved, icon type.
    group.extend_from_slice(&(ICON_SIZES.len() as u16).to_le_bytes());

    for (i, side) in ICON_SIZES.into_iter().enumerate() {
        let id = i as u16 + 1;
        let image = crane_bitmap(usize::from(side));
        write_resource(&mut out, RT_ICON, id, &image);
        group.extend_from_slice(&[side, side, 0, 0, 1, 0, 32, 0]);
        group.extend_from_slice(&(image.len() as u32).to_le_bytes());
        group.extend_from_slice(&id.to_le_bytes());
    }
    write_resource(&mut out, RT_GROUP_ICON, 101, &group);
    out
}

fn write_resource(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes());
    for value in [0xffff, kind, 0xffff, id] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&[0; 16]); // Version, flags, and neutral language.
    out.extend_from_slice(data);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn crane_bitmap(side: usize) -> Vec<u8> {
    let pixel_scale = 24.0 / side as f32;
    let mask_stride = side.div_ceil(32) * 4;
    let mut mask = vec![0; side * mask_stride];
    let mut bitmap = Vec::new();
    // BITMAPINFOHEADER: the height includes both the color pixels and the mask.
    for field in [
        40,
        side as u32,
        2 * side as u32,
        0x0020_0001,
        0,
        0,
        0,
        0,
        0,
        0,
    ] {
        bitmap.extend_from_slice(&field.to_le_bytes());
    }
    for row in 0..side {
        for col in 0..side {
            let mut white = 0.0;
            let mut alpha = 0.0;
            for dy in [0.125, 0.375, 0.625, 0.875] {
                for dx in [0.125, 0.375, 0.625, 0.875] {
                    let x = (col as f32 + dx) * pixel_scale;
                    let y = ((side - 1 - row) as f32 + dy) * pixel_scale;
                    if inside_crane(x, y) {
                        white += 1.0;
                        alpha += 1.0;
                    } else if [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)]
                        .iter()
                        .any(|&(dx, dy)| inside_crane(x + dx, y + dy))
                    {
                        alpha += 0.8;
                    }
                }
            }
            let grayscale = if alpha > 0.0 {
                (255.0 * white / alpha) as u8
            } else {
                0
            };
            bitmap.extend_from_slice(&[
                grayscale,
                grayscale,
                grayscale,
                (255.0 * alpha / 16.0) as u8,
            ]);
            if alpha == 0.0 {
                mask[row * mask_stride + col / 8] |= 0x80 >> (col % 8);
            }
        }
    }
    bitmap.extend_from_slice(&mask);
    bitmap
}

fn inside_crane(x: f32, y: f32) -> bool {
    CRANE.iter().any(|polygon| {
        let mut inside = false;
        for (&(ax, ay), &(bx, by)) in polygon.iter().zip(polygon.iter().cycle().skip(1)) {
            if (ay > y) != (by > y) && x < ax + (bx - ax) * (y - ay) / (by - ay) {
                inside = !inside;
            }
        }
        inside
    })
}
