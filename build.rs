// Build-time generation of the tray icons, pure Rust, no extra deps.
// Produces two 32x32 32bpp BGRA icons: teal circle with a white "pause" glyph
// (Active) and a white "play" glyph (inactive).
use std::env;
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy)]
enum Glyph {
    Pause,
    Play,
}

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let active_icon = make_icon(32, Glyph::Pause);
    let inactive_icon = make_icon(32, Glyph::Play);
    let active_path = out.join("faders_active.ico");
    let inactive_path = out.join("faders_inactive.ico");
    fs::write(&active_path, &active_icon).expect("write faders_active.ico");
    fs::write(&inactive_path, &inactive_icon).expect("write faders_inactive.ico");

    // Embed the Active icon as exe resource ID 1. gpui's window-class loader
    // uses LoadImageW(module, id=1, IMAGE_ICON), so every window (Options,
    // About, ...) shows this fixed Faders icon, independent of the tray icon.
    let rc_path = out.join("faders.rc");
    let ico_fwd = active_path.to_string_lossy().replace('\\', "/");
    fs::write(&rc_path, format!("1 ICON \"{}\"\n", ico_fwd)).expect("write faders.rc");
    let _ = embed_resource::compile(&rc_path, embed_resource::NONE);

    println!("cargo:rerun-if-changed=build.rs");
}

fn make_icon(size: u32, glyph: Glyph) -> Vec<u8> {
    let s = size as usize;
    let k = size as f32 / 32.0; // design coordinates are based on a 32px icon
    let mut px = vec![0u8; s * s * 4]; // top-down BGRA
    let cx = size as f32 / 2.0;
    let cy = size as f32 / 2.0;
    let r = size as f32 / 2.0 - 0.5;
    // Play triangle (pointing right), scaled from the 32px design.
    let tri = [
        (11.0 * k, 8.5 * k),
        (11.0 * k, 23.5 * k),
        (24.0 * k, 16.0 * k),
    ];
    for y in 0..s {
        for x in 0..s {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let i = (y * s + x) * 4;
            let in_circle = dx * dx + dy * dy <= r * r;
            let in_glyph = match glyph {
                Glyph::Pause => {
                    let (x0, x1) = (10.0 * k, 13.0 * k);
                    let (x2, x3) = (18.0 * k, 21.0 * k);
                    let (y0, y1) = (9.0 * k, 22.0 * k);
                    let fx = x as f32 + 0.5;
                    let fy = y as f32 + 0.5;
                    ((fx >= x0 && fx <= x1) || (fx >= x2 && fx <= x3))
                        && fy >= y0
                        && fy <= y1
                }
                Glyph::Play => in_triangle(
                    x as f32 + 0.5,
                    y as f32 + 0.5,
                    tri[0],
                    tri[1],
                    tri[2],
                ),
            };
            if in_circle {
                let (b, g, rr, a) = if in_glyph {
                    (255u8, 255, 255, 255)
                } else {
                    (0x73, 0xb6, 0x2b, 255) // teal #2bb673 (BGR)
                };
                px[i] = b;
                px[i + 1] = g;
                px[i + 2] = rr;
                px[i + 3] = a;
            } else {
                px[i + 3] = 0; // transparent
            }
        }
    }
    encode_ico(size, &px)
}

fn in_triangle(
    px: f32,
    py: f32,
    a: (f32, f32),
    b: (f32, f32),
    c: (f32, f32),
) -> bool {
    let d1 = (px - b.0) * (a.1 - b.1) - (a.0 - b.0) * (py - b.1);
    let d2 = (px - c.0) * (b.1 - c.1) - (b.0 - c.0) * (py - c.1);
    let d3 = (px - a.0) * (c.1 - a.1) - (c.0 - a.0) * (py - a.1);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

fn encode_ico(size: u32, top_down_bgra: &[u8]) -> Vec<u8> {
    let s = size as usize;
    let stride = s * 4;
    let pixels_len = stride * s;
    let and_row = ((s + 31) / 32) * 4;
    let and_len = and_row * s;
    let bytes_in_res = 40u32 + pixels_len as u32 + and_len as u32;
    let mut out = Vec::with_capacity(22 + bytes_in_res as usize);

    // ICONDIR
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    out.extend_from_slice(&1u16.to_le_bytes()); // count
    // ICONDIRENTRY
    out.push(size as u8);
    out.push(size as u8);
    out.push(0); // color count
    out.push(0); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bit count
    out.extend_from_slice(&bytes_in_res.to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes()); // image offset
    // BITMAPINFOHEADER
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(size as i32).to_le_bytes());
    out.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // height includes AND mask
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&((pixels_len + and_len) as u32).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    // pixels, bottom-up
    for row in (0..s).rev() {
        out.extend_from_slice(&top_down_bgra[row * stride..(row + 1) * stride]);
    }
    // AND mask (all zero; alpha channel carries transparency)
    out.extend(std::iter::repeat(0u8).take(and_len));
    out
}
