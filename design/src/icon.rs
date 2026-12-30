//! Higlo Capture launcher. Four corners and a focus dot.
//! Each Windows size is sampled independently. Keep the outer clear margin free for system overlays.
use std::{env, fs, path::PathBuf};
type Rgb = [f32; 3];
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0., 1.);
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}
// Work in coordinates measured from the centre, in units of one icon width.
// The four brackets share a right-angle bend. Thicken them at notification size.
fn bracket(x: f32, y: f32, small: bool) -> bool {
    let (a, b) = (x.abs().min(y.abs()), x.abs().max(y.abs()));
    let stroke = if small { 0.052 } else { 0.038 };
    let corner = if small { 0.278 } else { 0.286 };
    let bend = corner - 0.058;
    let dx = (a - bend).max(0.);
    let dy = (b - bend).max(0.);
    a >= 0.080 && b >= corner - stroke && (dx.hypot(dy) - 0.058).abs() <= stroke
}
fn sample(u: f32, v: f32, n: u32) -> Option<Rgb> {
    let (x, y) = (u - 0.5, v - 0.5);
    let small = n <= 24;
    let half = if small { 0.496 } else { 0.475 };
    let radius = if small { 0.125 } else { 0.151 };
    let dx = (x.abs() - half + radius).max(0.);
    let dy = (y.abs() - half + radius).max(0.);
    let edge = radius - dx.hypot(dy);
    if edge < 0. {
        return None;
    }
    if bracket(x, y, small) {
        return Some([250., 249., 240.]);
    }
    let d = x.hypot(y);
    if d <= if small { 0.147 } else { 0.140 } {
        return Some(mix([255., 132., 51.], [255., 89., 9.], y * 3. + 0.5));
    }
    if !small && d < 0.158 {
        return Some(mix([13., 13., 12.], [77., 76., 71.], y * 3. + 0.25));
    }
    let graphite = mix([57., 57., 54.], [31., 32., 30.], v);
    let bevel = if small { 0. } else { (1. - edge * 76.).max(0.) };
    Some(mix(
        graphite,
        if y < 0. {
            [127., 126., 119.]
        } else {
            [11., 12., 11.]
        },
        bevel,
    ))
}
fn render(n: u32) -> Vec<u8> {
    let aa = if n <= 64 { 10 } else { 4 };
    let mut out = Vec::new();
    for y in 0..n {
        for x in 0..n {
            let mut rgb = [0.; 3];
            let mut count = 0;
            for sy in 0..aa {
                for sx in 0..aa {
                    let u = (x as f32 + (sx as f32 + 0.5) / aa as f32) / n as f32;
                    let v = (y as f32 + (sy as f32 + 0.5) / aa as f32) / n as f32;
                    if let Some(c) = sample(u, v, n) {
                        count += 1;
                        for i in 0..3 {
                            rgb[i] += c[i]
                        }
                    }
                }
            }
            for q in rgb {
                out.push((q / count.max(1) as f32).round() as u8)
            }
            out.push(((count * 255 + aa * aa / 2) / (aa * aa)) as u8);
        }
    }
    out
}
fn main() {
    let dir = PathBuf::from(env::args().nth(1).unwrap());
    let sizes = [16u32, 20, 24, 28, 32, 40, 48, 64, 96, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut all = Vec::new();
    for n in sizes {
        let rgba = render(n);
        let mut img = Vec::new();
        for v in [40, n, n * 2, 0x00200001, 0, n * n * 4, 0, 0, 0, 0] {
            img.extend(v.to_le_bytes())
        }
        for row in rgba.chunks_exact(n as usize * 4).rev() {
            for a in row.chunks_exact(4) {
                img.extend([a[2], a[1], a[0], a[3]])
            }
        }
        let mut mask = vec![0; (4 * n.div_ceil(32) * n) as usize];
        for (y, row) in rgba.chunks_exact(n as usize * 4).rev().enumerate() {
            for (x, a) in row.chunks_exact(4).enumerate() {
                if a[3] == 0 {
                    mask[y * 4 * n.div_ceil(32) as usize + x / 8] |= 128 >> (x % 8);
                }
            }
        }
        img.extend(mask);
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((img.len() as u32).to_le_bytes());
        ico.extend(((6 + sizes.len() * 16 + all.len()) as u32).to_le_bytes());
        all.extend(img);
        if matches!(n, 16 | 24 | 32 | 48 | 128 | 256) {
            fs::write(dir.join(format!("mark-{n}.rgba")), rgba).unwrap();
        }
    }
    ico.extend(all);
    fs::write(dir.join("HigloCapture.ico"), ico).unwrap();
    fs::write(dir.join("mark-512.rgba"), render(512)).unwrap();
}
