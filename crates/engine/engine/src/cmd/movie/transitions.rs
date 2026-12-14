//! Slide transitions operate on the outgoing final frame and each incoming
//! frame. Effects without a raster implementation use a smooth cross-fade.
use kition_slide_render::Image;

fn blend_channel(old: u8, new: u8, t: f64) -> u8 {
    (f64::from(old) * (1.0 - t) + f64::from(new) * t).round() as u8
}

pub(super) fn blend(old: &Image, new: &Image, kind: &str, option: &str, t: f64) -> Vec<u8> {
    if t >= 1.0 || old.pixels.len() != new.pixels.len() {
        return new.pixels.clone();
    }
    let (w, h) = (new.width as usize, new.height as usize);
    let opt = option.to_ascii_lowercase();
    let (dx, dy) = match (opt.contains("left"), opt.contains("right"), opt.contains("up"), opt.contains("down")) {
        (left, right, up, down) if left || right || up || down => (i32::from(right) - i32::from(left), i32::from(down) - i32::from(up)),
        _ => (-1, 0),
    };
    let shift = ((dx as f64 * w as f64 * t).round() as i32, (dy as f64 * h as f64 * t).round() as i32);
    let mut out = vec![0; new.pixels.len()];
    let pixel = |x: i32, y: i32| {
        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 { None } else { Some((y as usize * w + x as usize) * 4) }
    };
    for (i, color) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i % w) as i32, (i / w) as i32);
        let (u, v) = ((x as f64 + 0.5) / w as f64, (y as f64 + 0.5) / h as f64);
        let a = (u * 2.0 - 1.0).abs();
        let b = (v * 2.0 - 1.0).abs();
        let from = &old.pixels[i * 4..][..4];
        let to = &new.pixels[i * 4..][..4];
        let amount = match kind {
            "push" | "cover" | "uncover" | "reveal" => {
                let moved = pixel(x - shift.0, y - shift.1);
                let incoming = pixel(x + dx * w as i32 - shift.0, y + dy * h as i32 - shift.1);
                let value = if matches!(kind, "uncover" | "reveal") {
                    moved.map_or(to, |at| &old.pixels[at..at + 4])
                } else if let Some(at) = incoming {
                    &new.pixels[at..at + 4]
                } else if kind == "push" {
                    moved.map_or(from, |at| &old.pixels[at..at + 4])
                } else {
                    from
                };
                color.copy_from_slice(value);
                continue;
            }
            "wipe" => {
                let x = if dx < 0 { 1.0 - u } else { u };
                let y = if dy < 0 { 1.0 - v } else { v };
                let pos = (x * dx.abs() as f64 + y * dy.abs() as f64) / (dx.abs() + dy.abs()) as f64;
                f64::from(pos < t)
            }
            "split" => {
                let d = if opt.starts_with("vertical") { a } else { b };
                f64::from(if opt.ends_with("in") { 1.0 - d < t } else { d < t })
            }
            "blinds" => f64::from(((if opt == "horizontal" { v } else { u }) * 8.0).fract() < t),
            "checker" => f64::from(((u * 12.0 + (v * 8.0).floor() * 0.5).fract()) < t),
            "clock" => f64::from((u - 0.5).atan2(0.5 - v).rem_euclid(std::f64::consts::TAU) < t * std::f64::consts::TAU),
            "shape" => {
                let r = match option {
                    "diamond" => (a + b) * 0.5,
                    "plus" => a.min(b),
                    _ => a.hypot(b) * std::f64::consts::FRAC_1_SQRT_2,
                };
                f64::from(if option == "in" { 1.0 - r < t } else { r < t })
            }
            "randomBar" | "dissolve" => {
                let n = if kind == "dissolve" {
                    i
                } else if opt == "vertical" {
                    x as usize
                } else {
                    y as usize
                };
                let hash = (n as u32).wrapping_mul(0x9e3779b9);
                f64::from((hash ^ (hash >> 16)) as f64 / (u32::MAX as f64) < t)
            }
            "flash" | "fade" if kind == "flash" || option == "throughBlack" => {
                let mid = if kind == "flash" { 255 } else { 0 };
                for c in 0..3 {
                    color[c] = if t < 0.5 { blend_channel(from[c], mid, t * 2.0) } else { blend_channel(mid, to[c], t * 2.0 - 1.0) };
                }
                color[3] = 255;
                continue;
            }
            _ => t,
        };
        for c in 0..4 {
            color[c] = blend_channel(from[c], to[c], amount)
        }
    }
    out
}
