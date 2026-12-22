//! Decoded pictures shared by every render on this process, keyed by the media bytes' address and
//! the requested size level and adjustments, so each picture is decoded once per size.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use kition_slide_model::style::PictureAdjust;
use vello_cpu::Pixmap;

#[cfg(test)]
mod bilevel_tests;
mod shrink;

const BUDGET: usize = 512 << 20;

struct Entry {
    _bytes: Arc<Vec<u8>>,
    pm: Arc<Pixmap>,
    stamp: u64,
}

#[derive(Default)]
struct Cache {
    map: HashMap<(usize, u32, u64), Entry>,
    bytes: usize,
    clock: u64,
    bad: HashMap<usize, Arc<Vec<u8>>>,
    /// Pictures' average colours by bytes address, as long as the bytes are held ([`average_color`]).
    averages: HashMap<usize, (Weak<Vec<u8>>, Option<[u8; 3]>)>,
    /// GIFs by bytes address and adjustments (`None`: not animated); the bytes stay alive with them.
    anims: HashMap<(usize, u64), (Arc<Vec<u8>>, Option<Arc<Anim>>)>,
}

/// Longest side, total decoded size and frame count kept for one animated GIF; the largest canvas
/// decoded at all; and the decoded size of all cached GIFs together. Hostile GIFs (millions of
/// tiny frames, a huge canvas) stop at these instead of exhausting memory.
const GIF_SIDE: u32 = 1024;
const GIF_BUDGET: usize = 64 << 20;
const GIF_MAX_FRAMES: usize = 1000;
const GIF_MAX_CANVAS: u64 = 4096 * 4096;
const GIF_CACHE_BUDGET: usize = 192 << 20;

/// The frames of an animated GIF and when each one ends, in seconds from the start of a loop.
struct Anim {
    frames: Vec<Arc<Pixmap>>,
    ends: Vec<f64>,
}

impl Anim {
    /// Decoded bytes held by the frames.
    fn bytes(&self) -> usize {
        self.frames.iter().map(|f| f.width() as usize * f.height() as usize * 4).sum()
    }

    /// The frame showing `t` seconds into the (looping) animation and the seconds until the next.
    fn at(&self, t: f64) -> (usize, f64) {
        let total = self.ends.last().copied().unwrap_or(0.0);
        if total <= 0.0 || !t.is_finite() {
            return (0, 1.0);
        }
        let local = t.max(0.0) % total;
        let i = self.ends.partition_point(|e| *e <= local).min(self.ends.len().saturating_sub(1));
        (i, (self.ends.get(i).copied().unwrap_or(total) - local).max(0.001))
    }
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Cache) -> R) -> R {
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Cache::default))
}

fn adjust_key(a: &PictureAdjust) -> u64 {
    let mut h: u64 = 1469598103934665603;
    let mut mix = |v: u64| {
        h ^= v;
        h = h.wrapping_mul(1099511628211);
    };
    mix(a.brightness.to_bits());
    mix(a.contrast.to_bits());
    mix(a.saturation.unwrap_or(1.0).to_bits());
    mix(a.grayscale as u64);
    mix(a.bi_level.is_some() as u64);
    if let Some(threshold) = a.bi_level {
        mix(threshold.to_bits());
    }
    mix(a.sharpen.to_bits());
    if let Some(c) = clear_rgb(a) {
        mix(((c.0 as u64) << 16) | ((c.1 as u64) << 8) | c.2 as u64 | 1 << 40);
    }
    if let Some((d, l)) = duotone_rgb(a) {
        mix(((d.r as u64) << 16) | ((d.g as u64) << 8) | d.b as u64 | 2 << 40);
        mix(((l.r as u64) << 16) | ((l.g as u64) << 8) | l.b as u64 | 3 << 40);
    }
    h
}

/// A duotone whose two colours are plain RGB (callers resolve theme colours first): pixels map
/// from the dark colour to the light one by their luminance.
/// The colour a picture makes clear, as the file gives it (an RGB colour; others are not drawn).
fn clear_rgb(a: &PictureAdjust) -> Option<kition_slide_color::Rgb> {
    match &a.clear_color.as_ref()?.base {
        kition_slide_model::style::ColorBase::Rgb(rgb) => Some(*rgb),
        _ => None,
    }
}

fn duotone_rgb(a: &PictureAdjust) -> Option<(kition_slide_color::Rgba, kition_slide_color::Rgba)> {
    use kition_slide_model::style::ColorBase;
    let [d, l] = a.duotone.as_ref()?;
    match (&d.base, &l.base) {
        (ColorBase::Rgb(_), ColorBase::Rgb(_)) => {
            let scheme = kition_slide_color::ColorScheme::default();
            Some((kition_slide_color::resolve(d, &scheme, None), kition_slide_color::resolve(l, &scheme, None)))
        }
        _ => None,
    }
}

/// Decode encoded bytes (PNG, JPEG, GIF, WebP, BMP, TIFF, and WMF/EMF metafiles drawn at up to
/// 1024 pixels) to straight RGBA.
pub fn decode(bytes: &[u8]) -> Option<image::RgbaImage> {
    decode_at(bytes, 1024.0).map(image::DynamicImage::into_rgba8)
}

/// [`decode`] in the pixels the format has (a photo's have no alpha), drawing a metafile with its
/// longer side near `want` pixels.
fn decode_at(bytes: &[u8], want: f64) -> Option<image::DynamicImage> {
    if bytes.len() > 512 << 20 {
        return None;
    }
    if crate::metafile::is_metafile(bytes) {
        return crate::metafile::rasterize(bytes, want).map(image::DynamicImage::ImageRgba8);
    }
    let img = image::load_from_memory(bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 || (w as u64) * (h as u64) > 400_000_000 {
        return None;
    }
    Some(img)
}

/// The average colour of a picture's opaque pixels, worked out once per picture: from the pixels
/// decoded to draw it when it was drawn, so that asking about a slide does not decode its photo again.
pub fn average_color(bytes: &Arc<Vec<u8>>) -> Option<[u8; 3]> {
    if let Some(color) = with(|c| c.averages.get(&(Arc::as_ptr(bytes) as usize)).filter(|(of, _)| of.strong_count() > 0).map(|(_, color)| *color)) {
        return color;
    }
    DECODED.set(DECODED.get().wrapping_add(1));
    let color = decode(bytes).and_then(|image| average(image.width(), image.height(), |x, y| image.get_pixel(x, y).0));
    note_average(bytes, color);
    color
}

fn note_average(bytes: &Arc<Vec<u8>>, color: Option<[u8; 3]>) {
    with(|c| {
        c.averages.retain(|_, (of, _)| of.strong_count() > 0);
        c.averages.insert(Arc::as_ptr(bytes) as usize, (Arc::downgrade(bytes), color));
    });
}

/// The average of some 40,000 pixels spread over a picture, those that are opaque.
fn average(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Option<[u8; 3]> {
    let (mut sum, mut n) = ([0u64; 3], 0u64);
    let count = u64::from(width) * u64::from(height);
    let step = usize::try_from(count / 40_000).unwrap_or(usize::MAX).max(1);
    for at in (0..count).step_by(step) {
        let pixel = pixel((at % u64::from(width)) as u32, (at / u64::from(width)) as u32);
        if pixel[3] < 128 {
            continue;
        }
        for (total, channel) in sum.iter_mut().zip(pixel) {
            *total += u64::from(channel);
        }
        n += 1;
    }
    (n > 0).then(|| sum.map(|total| u8::try_from(total / n).unwrap_or(u8::MAX)))
}

/// The size a picture shows at 100 % (a tile's size at scale 1), in points: its pixels at the
/// resolution the file states (PNG `pHYs`, JPEG JFIF density), or one point per pixel (72 dpi)
/// when it states none.
pub fn natural_size(bytes: &[u8]) -> Option<(f64, f64)> {
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_dimensions().ok()?;
    let (dx, dy) = resolution(bytes).filter(|(x, y)| (1.0..=10_000.0).contains(x) && (1.0..=10_000.0).contains(y)).unwrap_or((72.0, 72.0));
    Some((w as f64 * 72.0 / dx, h as f64 * 72.0 / dy))
}

/// Dots per inch a PNG (`pHYs` in metres) or JPEG (JFIF density in inches or centimetres) states.
fn resolution(b: &[u8]) -> Option<(f64, f64)> {
    let be32 = |i: usize| b.get(i..i + 4).map(|v| u32::from_be_bytes([v[0], v[1], v[2], v[3]]));
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut i = 8;
        while let (Some(len), Some(kind)) = (be32(i), b.get(i + 4..i + 8)) {
            match kind {
                b"pHYs" if b.get(i + 16) == Some(&1) => return Some((be32(i + 8)? as f64 * 0.0254, be32(i + 12)? as f64 * 0.0254)),
                b"pHYs" | b"IDAT" | b"IEND" => return None,
                _ => i = i.checked_add(12)?.checked_add(len as usize)?,
            }
        }
        return None;
    }
    if b.starts_with(&[0xFF, 0xD8]) && b.get(6..11) == Some(b"JFIF\0") {
        let be16 = |i: usize| b.get(i..i + 2).map(|v| u16::from_be_bytes([v[0], v[1]]) as f64);
        let k = match b.get(13)? {
            1 => 1.0,
            2 => 2.54,
            _ => return None,
        };
        return Some((be16(14)? * k, be16(16)? * k));
    }
    None
}

thread_local! {
    static DECODED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// How many pictures this thread decoded to draw slides, those kept from before not counted.
pub fn decoded() -> u32 {
    DECODED.get()
}

/// A premultiplied pixmap of the picture, downsampled so its longer side is near `want` px.
pub fn decode_for(bytes: &Arc<Vec<u8>>, want: f64, adj: &PictureAdjust) -> Option<Arc<Pixmap>> {
    let addr = Arc::as_ptr(bytes) as usize;
    if with(|c| c.bad.contains_key(&addr)) {
        return None;
    }
    // Power-of-two size buckets so zooming doesn't re-decode every frame.
    let bucket = (want.max(16.0).log2().ceil() as u32).min(15);
    let key = (addr, bucket, adjust_key(adj));
    if let Some(pm) = with(|c| {
        c.clock += 1;
        let clock = c.clock;
        c.map.get_mut(&key).map(|e| {
            e.stamp = clock;
            e.pm.clone()
        })
    }) {
        return Some(pm);
    }
    DECODED.set(DECODED.get().wrapping_add(1));
    let Some(img) = decode_at(bytes, (1u32 << bucket) as f64) else {
        with(|c| {
            c.bad.insert(addr, bytes.clone());
        });
        return None;
    };
    match &img {
        image::DynamicImage::ImageRgb8(rgb) => note_average(
            bytes,
            average(rgb.width(), rgb.height(), |x, y| {
                let [r, g, b] = rgb.get_pixel(x, y).0;
                [r, g, b, 255]
            }),
        ),
        image::DynamicImage::ImageRgba8(rgba) if !crate::metafile::is_metafile(bytes) => {
            note_average(bytes, average(rgba.width(), rgba.height(), |x, y| rgba.get_pixel(x, y).0));
        }
        _ => {}
    }
    let target = 1u32 << bucket;
    let (w, h) = (img.width(), img.height());
    let mut img = if w.max(h) > target.max(16) && w.max(h) > 4096.min(target * 2) {
        let k = target as f64 / w.max(h) as f64;
        let (nw, nh) = (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1));
        shrink::shrink(&img, nw, nh)
    } else {
        img.into_rgba8()
    };
    apply_adjust(&mut img, adj);
    let (w, h) = img.dimensions();
    let pm = pixmap(&img)?;
    with(|c| {
        c.clock += 1;
        let n = w as usize * h as usize * 4;
        c.bytes += n;
        c.map.insert(key, Entry { _bytes: bytes.clone(), pm: pm.clone(), stamp: c.clock });
        while c.bytes > BUDGET && c.map.len() > 1 {
            let Some(oldest) = c.map.iter().min_by_key(|(_, e)| e.stamp).map(|(k, _)| *k) else { break };
            if let Some(e) = c.map.remove(&oldest) {
                c.bytes = c.bytes.saturating_sub(e.pm.width() as usize * e.pm.height() as usize * 4);
            }
        }
    });
    Some(pm)
}

/// Straight RGBA to a premultiplied pixmap.
pub(crate) fn pixmap_of(img: &image::RgbaImage) -> Option<Arc<Pixmap>> {
    pixmap(img)
}

fn pixmap(img: &image::RgbaImage) -> Option<Arc<Pixmap>> {
    let (w, h) = img.dimensions();
    if w > u16::MAX as u32 || h > u16::MAX as u32 {
        return None;
    }
    let data: Vec<vello_cpu::color::PremulRgba8> = img
        .pixels()
        .map(|p| {
            let a = p[3] as u16;
            let m = |c: u8| ((c as u16 * a + 127) / 255) as u8;
            vello_cpu::color::PremulRgba8 { r: m(p[0]), g: m(p[1]), b: m(p[2]), a: p[3] }
        })
        .collect();
    Some(Arc::new(Pixmap::from_parts(data, w as u16, h as u16)))
}

/// Decode every frame of an animated GIF (`None` for a still or broken one).
fn decode_anim(bytes: &[u8], adj: &PictureAdjust) -> Option<Anim> {
    use image::{AnimationDecoder, ImageDecoder};
    let mut dec = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    dec.set_limits(image::Limits::default()).ok()?;
    let (w, h) = dec.dimensions();
    if w == 0 || h == 0 || (w as u64) * (h as u64) > GIF_MAX_CANVAS {
        return None;
    }
    let k = (GIF_SIDE as f64 / w.max(h) as f64).min(1.0);
    let (nw, nh) = (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1));
    let size = nw as usize * nh as usize * 4;
    let (mut frames, mut ends, mut t) = (Vec::new(), Vec::new(), 0.0);
    for f in dec.into_frames() {
        let Ok(f) = f else { break };
        if frames.len() >= GIF_MAX_FRAMES || (frames.len() + 1) * size > GIF_BUDGET {
            log::info!("animated GIF: keeping its first {} frames", frames.len());
            break;
        }
        let (n, d) = f.delay().numer_denom_ms();
        let ms = if d == 0 { 0.0 } else { n as f64 / d as f64 };
        // Like browsers: frames of 10 ms or less show for 100 ms.
        t += if ms <= 10.0 { 0.1 } else { ms / 1000.0 };
        let mut img = f.into_buffer();
        if img.dimensions() != (nw, nh) {
            img = image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle);
        }
        apply_adjust(&mut img, adj);
        frames.push(pixmap(&img)?);
        ends.push(t);
    }
    (frames.len() > 1).then_some(Anim { frames, ends })
}

/// The decoded animation of GIF bytes, once per bytes and adjustments.
fn anim(bytes: &Arc<Vec<u8>>, adj: &PictureAdjust) -> Option<Arc<Anim>> {
    if !bytes.starts_with(b"GIF8") {
        return None;
    }
    let key = (Arc::as_ptr(bytes) as usize, adjust_key(adj));
    if let Some(a) = with(|c| c.anims.get(&key).map(|e| e.1.clone())) {
        return a;
    }
    let a = decode_anim(bytes, adj).map(Arc::new);
    with(|c| {
        let held: usize = c.anims.values().filter_map(|e| e.1.as_ref()).map(|a| a.bytes()).sum();
        if held + a.as_ref().map_or(0, |a| a.bytes()) > GIF_CACHE_BUDGET || c.anims.len() >= 64 {
            c.anims.clear();
        }
        c.anims.insert(key, (bytes.clone(), a.clone()));
    });
    a
}

/// For an animated GIF: the frame showing `t` seconds into its (looping) play and the seconds until
/// the next frame. `None` for anything else.
pub fn gif_frame(bytes: &Arc<Vec<u8>>, adj: &PictureAdjust, t: f64) -> Option<(usize, f64)> {
    anim(bytes, adj).map(|a| a.at(t))
}

/// The frame of an animated GIF at `t` seconds.
pub(crate) fn gif_pixmap(bytes: &Arc<Vec<u8>>, adj: &PictureAdjust, t: f64) -> Option<Arc<Pixmap>> {
    let a = anim(bytes, adj)?;
    a.frames.get(a.at(t).0).cloned()
}

fn apply_adjust(img: &mut image::RgbaImage, a: &PictureAdjust) {
    let sat = a.saturation.unwrap_or(1.0);
    if a.brightness == 0.0
        && a.contrast == 0.0
        && sat == 1.0
        && !a.grayscale
        && a.bi_level.is_none()
        && a.clear_color.is_none()
        && a.duotone.is_none()
    {
        return;
    }
    let b = a.brightness.clamp(-1.0, 1.0) * 255.0;
    let c = a.contrast.clamp(-1.0, 1.0);
    let cf = if c >= 0.0 { 1.0 / (1.0 - c * 0.99) } else { 1.0 + c };
    let duo = duotone_rgb(a);
    for p in img.pixels_mut() {
        if let Some(cc) = clear_rgb(a)
            && (p[0] as i32 - cc.0 as i32).abs() < 8
            && (p[1] as i32 - cc.1 as i32).abs() < 8
            && (p[2] as i32 - cc.2 as i32).abs() < 8
        {
            p[3] = 0;
            continue;
        }
        let mut rgb = [p[0] as f64, p[1] as f64, p[2] as f64];
        let y = 0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2];
        let s = if a.grayscale { 0.0 } else { sat };
        for v in &mut rgb {
            *v = y + (*v - y) * s;
            *v = (*v - 128.0) * cf + 128.0 + b;
        }
        if let Some((d, l)) = duo {
            let t = ((0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2]) / 255.0).clamp(0.0, 1.0);
            let ramp = |a: u8, b: u8| a as f64 + (b as f64 - a as f64) * t;
            rgb = [ramp(d.r, l.r), ramp(d.g, l.g), ramp(d.b, l.b)];
        }
        if let Some(threshold) = a.bi_level {
            // Apply after the existing corrections. Arbitrary authored ordering of
            // mixed picture effects is not represented by PictureAdjust yet.
            // These are the same luminance weights as above, scaled to integers
            // so white and exact threshold equality are not rounded below the cutoff.
            let luminance = (299.0 * rgb[0] + 587.0 * rgb[1] + 114.0 * rgb[2]) / 255_000.0;
            let value = if luminance < threshold.clamp(0.0, 1.0) { 0.0 } else { 255.0 };
            rgb = [value; 3];
        }
        for (i, v) in rgb.iter().enumerate() {
            if let Some(ch) = p.0.get_mut(i) {
                *ch = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    fn png(w: u32, h: u32, phys: Option<(u32, u8)>) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbaImage::from_pixel(w, h, image::Rgba([1, 2, 3, 255]))
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .expect("png");
        if let Some((ppm, unit)) = phys {
            // A pHYs chunk right after IHDR (8 signature + 25 IHDR bytes).
            let mut chunk = b"pHYs".to_vec();
            chunk.extend(ppm.to_be_bytes());
            chunk.extend(ppm.to_be_bytes());
            chunk.push(unit);
            let crc = chunk.iter().fold(!0u32, |mut c, &b| {
                c ^= b as u32;
                for _ in 0..8 {
                    c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                }
                c
            });
            let mut c = 9u32.to_be_bytes().to_vec();
            c.extend(&chunk);
            c.extend((!crc).to_be_bytes());
            out.splice(33..33, c);
        }
        out
    }

    /// Going to a slide decoded its photo to draw it, and again to say what colour its text is on.
    #[test]
    fn a_drawn_picture_gives_its_average_colour_without_being_decoded_again() {
        let mut seed = 7u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        };
        let clear = image::RgbaImage::from_fn(600, 400, |x, _| image::Rgba([noise(), (x / 3) as u8, noise() / 2, noise()]));
        let clear = image::DynamicImage::ImageRgba8(clear);
        for picture in [clear.to_rgb8().into(), clear] {
            let mut png = std::io::Cursor::new(Vec::new());
            picture.write_to(&mut png, image::ImageFormat::Png).expect("png");
            let (drawn, asked) = (Arc::new(png.get_ref().clone()), Arc::new(png.into_inner()));
            decode_for(&drawn, 100.0, &PictureAdjust::default()).expect("decodes");
            let before = decoded();
            let color = average_color(&drawn);
            assert_eq!(decoded(), before, "drawn already");
            assert!(color.is_some());
            assert_eq!(color, average_color(&asked), "the colour of the same picture that was never drawn");
            assert_eq!(decoded(), before + 1);
            average_color(&asked);
            assert_eq!(decoded(), before + 1, "once");
        }
    }

    #[test]
    fn duotone_maps_luminance_between_its_colours() {
        use kition_slide_model::style::Color;
        let mut img = image::RgbaImage::from_pixel(2, 1, image::Rgba([0, 0, 0, 255]));
        img.put_pixel(1, 0, image::Rgba([255, 255, 255, 200]));
        let adj = PictureAdjust {
            duotone: Some([Color::from(kition_slide_color::Rgba::rgb(200, 0, 0)), Color::from(kition_slide_color::Rgba::rgb(255, 255, 255))]),
            ..Default::default()
        };
        apply_adjust(&mut img, &adj);
        assert_eq!(img.get_pixel(0, 0).0, [200, 0, 0, 255]);
        assert_eq!(img.get_pixel(1, 0).0, [255, 255, 255, 200]);
        // Theme colours the caller left unresolved change nothing.
        let mut img2 = image::RgbaImage::from_pixel(1, 1, image::Rgba([10, 20, 30, 255]));
        let theme = PictureAdjust {
            duotone: Some([Color::theme(kition_slide_color::SchemeSlot::Accent1), Color::from(kition_slide_color::Rgba::WHITE)]),
            ..Default::default()
        };
        apply_adjust(&mut img2, &theme);
        assert_eq!(img2.get_pixel(0, 0).0, [10, 20, 30, 255]);
        assert_ne!(adjust_key(&adj), adjust_key(&PictureAdjust::default()));
    }

    #[test]
    fn natural_size_follows_the_stated_resolution() {
        assert_eq!(natural_size(&png(144, 72, None)), Some((144.0, 72.0)));
        // 3780 px per metre = 96 dpi.
        let (w, h) = natural_size(&png(96, 48, Some((3780, 1)))).expect("size");
        assert!((w - 72.0).abs() < 0.1 && (h - 36.0).abs() < 0.1, "{w} {h}");
        // An aspect ratio only (unit 0) states no resolution.
        assert_eq!(natural_size(&png(10, 10, Some((3780, 0)))), Some((10.0, 10.0)));
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg).encode(&[0u8; 4 * 4 * 3], 4, 4, image::ExtendedColorType::Rgb8).expect("jpeg");
        // The encoder writes JFIF with an aspect ratio only: patch in 150 dpi.
        assert_eq!(&jpeg[6..11], b"JFIF\0");
        jpeg[13] = 1;
        jpeg[14..16].copy_from_slice(&150u16.to_be_bytes());
        jpeg[16..18].copy_from_slice(&150u16.to_be_bytes());
        let (w, _) = natural_size(&jpeg).expect("size");
        assert!((w - 4.0 * 72.0 / 150.0).abs() < 1e-9);
        assert_eq!(natural_size(b"not a picture"), None);
    }

    #[test]
    fn a_gif_of_many_tiny_frames_keeps_only_the_frame_cap() {
        use image::{Delay, Frame, Rgba, RgbaImage};
        let frames = (0..GIF_MAX_FRAMES + 200).map(|i| {
            let c = if i % 2 == 0 { [255, 0, 0, 255] } else { [0, 0, 255, 255] };
            Frame::from_parts(RgbaImage::from_pixel(1, 1, Rgba(c)), 0, 0, Delay::from_numer_denom_ms(20, 1))
        });
        let mut out = Vec::new();
        image::codecs::gif::GifEncoder::new(&mut out).encode_frames(frames).expect("gif");
        let a = decode_anim(&out, &PictureAdjust::default()).expect("animated");
        assert_eq!(a.frames.len(), GIF_MAX_FRAMES);
        assert_eq!(a.ends.len(), GIF_MAX_FRAMES);
    }
}
