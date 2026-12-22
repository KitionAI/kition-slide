//! Makes a decoded picture smaller, as `image::imageops::resize` does with its `Triangle` filter
//! and with the very same result, in about half the time: the rows are summed one after another
//! instead of column by column, and an opaque picture has no fourth channel to carry.

use image::{DynamicImage, RgbaImage};

/// `img` at `width` by `height` pixels.
pub(super) fn shrink(img: &DynamicImage, width: u32, height: u32) -> RgbaImage {
    let from = (img.width(), img.height());
    let to = (width, height);
    let data = match img {
        DynamicImage::ImageRgb8(rgb) => sampled::<3>(rgb.as_raw(), from, to),
        DynamicImage::ImageRgba8(rgba) => sampled::<4>(rgba.as_raw(), from, to),
        other => sampled::<4>(other.to_rgba8().as_raw(), from, to),
    };
    RgbaImage::from_raw(width, height, data).unwrap_or_else(|| RgbaImage::new(width, height))
}

/// For each of `to` pixels along a side of `from`: the first pixel it covers and the share of each.
fn shares(from: u32, to: u32) -> Vec<(usize, Vec<f32>)> {
    let ratio = from as f32 / to as f32;
    let reach = ratio.max(1.0);
    (0..to)
        .map(|at| {
            let centre = (at as f32 + 0.5) * ratio;
            let first = ((centre - reach).floor() as i64).clamp(0, i64::from(from) - 1);
            let end = ((centre + reach).ceil() as i64).clamp(first + 1, i64::from(from));
            let centre = centre - 0.5;
            let mut shares: Vec<f32> = (first..end).map(|i| (1.0 - ((i as f32 - centre) / reach).abs()).max(0.0)).collect();
            let sum = shares.iter().fold(0.0, |sum, share| sum + share);
            for share in &mut shares {
                *share /= sum;
            }
            (first as usize, shares)
        })
        .collect()
}

fn sampled<const N: usize>(pixels: &[u8], from: (u32, u32), to: (u32, u32)) -> Vec<u8> {
    let stride = from.0 as usize * N;
    let across = shares(from.0, to.0);
    let mut row = vec![0.0f32; stride];
    let mut out = Vec::with_capacity(to.0 as usize * to.1 as usize * 4);
    for (top, down) in shares(from.1, to.1) {
        row.fill(0.0);
        for (line, share) in pixels.chunks_exact(stride).skip(top).zip(&down) {
            for (sum, channel) in row.iter_mut().zip(line) {
                *sum += f32::from(*channel) * share;
            }
        }
        let (line, _) = row.as_chunks::<N>();
        for (left, shares) in &across {
            let mut sums = [0.0f32; N];
            for (pixel, share) in line.iter().skip(*left).zip(shares) {
                for (sum, channel) in sums.iter_mut().zip(pixel) {
                    *sum += channel * share;
                }
            }
            let mut pixel = [255u8; 4];
            for (byte, sum) in pixel.iter_mut().zip(sums) {
                *byte = nearest(sum);
            }
            out.extend_from_slice(&pixel);
        }
    }
    out
}

/// The nearest whole number of a channel, halves up.
fn nearest(value: f32) -> u8 {
    let value = value.clamp(0.0, 255.0);
    let whole = value as u8;
    whole + u8::from(value - f32::from(whole) >= 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::imageops::{FilterType, resize};

    /// Every byte is what the crate's own resampler gives: opaque and transparent pictures, sides
    /// that divide evenly and sides that do not, much smaller and a little smaller.
    #[test]
    fn it_gives_the_very_pixels_of_the_crates_resampler() {
        let mut seed = 7u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        };
        for (w, h) in [(97, 61), (128, 64), (33, 200), (300, 7)] {
            let rgba = RgbaImage::from_fn(w, h, |x, y| image::Rgba([noise(), (x * 3) as u8, (y * 5) as u8, noise()]));
            let opaque = DynamicImage::ImageRgba8(rgba.clone()).to_rgb8();
            for (nw, nh) in [(16, 9), (32, 32), (90, 7), (5, 5), (1, 1)] {
                assert_eq!(
                    shrink(&DynamicImage::ImageRgba8(rgba.clone()), nw, nh),
                    resize(&rgba, nw, nh, FilterType::Triangle),
                    "{w}x{h} to {nw}x{nh}"
                );
                let same = resize(&DynamicImage::ImageRgb8(opaque.clone()).to_rgba8(), nw, nh, FilterType::Triangle);
                assert_eq!(shrink(&DynamicImage::ImageRgb8(opaque.clone()), nw, nh), same, "opaque, {w}x{h} to {nw}x{nh}");
            }
        }
        let gray = DynamicImage::ImageLuma8(image::GrayImage::from_fn(40, 30, |x, y| image::Luma([(x * y) as u8])));
        assert_eq!(shrink(&gray, 10, 9), resize(&gray.to_rgba8(), 10, 9, FilterType::Triangle), "another pixel format");
    }
}
