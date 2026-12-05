//! What a .pptx file stores of a value, one function per kind of
//! quantity: the unit the file counts in (`*_units`) and the value read back from it. These are
//! kition-office-core's `stored::quant`, the grid every Office kit stores its values on.
//!
//! The rule: a value enters the model as the file stores it. A command that computes a length, an
//! angle or a fraction (a box grown to fit its text, a size scaled, a shrink-to-fit scale) gives
//! the model the value these functions answer, so the document held in memory is the document
//! the saved file opens as. A difference between the two reads as a change by someone else when
//! the file is read again (the agents' premise guard compares them), so a value the file cannot
//! hold never enters the model. The .pptx writer and reader count in the same units through
//! these functions.

pub use kition_office_core::stored::quant::{
    MAX_EMU, angle, angle_offset, angle_offset_units, angle_units, extent, fraction, fraction_units, is_length, length, length_units,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EMU_PER_PT;

    #[test]
    fn each_kind_is_what_the_file_reads_back() {
        // A box a text grew to fit, a resize, a rotation, a shrink scale.
        assert_eq!(length(93.599_999_999_999_98), 93.6);
        assert_eq!(length(71.999_999_999_999_99), 72.0);
        assert_eq!(length(61.111), 776_110.0 / EMU_PER_PT);
        assert_eq!(extent(-3.0), 0.0);
        assert_eq!(angle(12.345_000_000_000_027), 12.345);
        assert_eq!(angle(-10.0), 350.0);
        assert_eq!(fraction(0.967_919_921_875_000_1), 0.96792);
        assert_eq!(fraction(0.025_664_062_499_999_93), 0.02566);
        // Stored values are fixed points.
        for v in [0.0, 1.0, 93.6, 72.0, 776_110.0 / EMU_PER_PT] {
            assert!(is_length(v));
            assert_eq!(length(length(v)), length(v));
        }
        assert_eq!(angle(angle(359.999_999_9)), angle(359.999_999_9));
        assert_eq!(length(f64::NAN), 0.0);
    }
}
