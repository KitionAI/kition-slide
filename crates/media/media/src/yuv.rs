use kition_media_playback::yuv::{Matrix, Planes, to_rgba};

mod tests {
    use super::*;

    fn one(y: u8, u: u8, v: u8, full: bool) -> [u8; 4] {
        let p = Planes { y: &[y], u: &[u], v: &[v], y_stride: 1, c_stride: 1, width: 1, height: 1, sx: 0, sy: 0, bits: 8, mono: false };
        let o = to_rgba(&p, Matrix::Bt709, full);
        [o[0], o[1], o[2], o[3]]
    }

    #[test]
    fn limited_range_black_white_and_red() {
        assert_eq!(one(16, 128, 128, false), [0, 0, 0, 255]);
        assert_eq!(one(235, 128, 128, false), [255, 255, 255, 255]);
        // BT.709 red: Y 63, Cb 102, Cr 240.
        let r = one(63, 102, 240, false);
        assert!(r[0] > 250 && r[1] < 5 && r[2] < 5, "{r:?}");
    }

    #[test]
    fn full_range_grey() {
        assert_eq!(one(128, 128, 128, true), [128, 128, 128, 255]);
    }

    #[test]
    fn ten_bit_white() {
        let y = [940u16];
        let c = [512u16];
        let p = Planes { y: &y, u: &c, v: &c, y_stride: 1, c_stride: 1, width: 1, height: 1, sx: 0, sy: 0, bits: 10, mono: false };
        assert_eq!(to_rgba(&p, Matrix::Bt709, false), vec![255, 255, 255, 255]);
    }
}
