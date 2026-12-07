#![allow(clippy::unwrap_used)]

use super::{Axis, AxisKind, Line, axis_line};
use kition_slide_color::Rgba;
use kition_slide_model::style::{Color, LineEnd, LineEndKind};

fn axis(kind: AxisKind, reversed: bool) -> Axis {
    Axis {
        kind,
        reversed,
        stroke: Some(Line {
            head: Some(LineEnd {
                kind: kition_slide_model::style::LineEndKind::Diamond,
                width: kition_slide_model::style::LineEndSize::Small,
                length: kition_slide_model::style::LineEndSize::Large,
            }),
            tail: Some(LineEnd {
                kind: kition_slide_model::style::LineEndKind::Triangle,
                width: kition_slide_model::style::LineEndSize::Large,
                length: kition_slide_model::style::LineEndSize::Small,
            }),
            ..Line::solid(Color::from(Rgba::BLACK), 1.75)
        }),
        ..Default::default()
    }
}

fn check(axis: &Axis, along_x: bool, first_kind: LineEndKind, last_kind: LineEndKind) {
    let line = axis_line(axis, along_x).unwrap();
    assert_eq!(line.head.as_ref().unwrap().kind, first_kind);
    assert_eq!(line.tail.as_ref().unwrap().kind, last_kind);
    assert_eq!(line.width, Some(1.75));
    assert_eq!(axis.stroke.as_ref().unwrap().head.as_ref().unwrap().kind, LineEndKind::Diamond, "the source axis remains immutable");
}

#[test]
fn value_axes_attach_tail_to_maximum_in_both_orientations() {
    check(&axis(AxisKind::Value, false), true, LineEndKind::Diamond, LineEndKind::Triangle);
    check(&axis(AxisKind::Value, false), false, LineEndKind::Triangle, LineEndKind::Diamond);
    check(&axis(AxisKind::Value, true), true, LineEndKind::Triangle, LineEndKind::Diamond);
    check(&axis(AxisKind::Value, true), false, LineEndKind::Diamond, LineEndKind::Triangle);
}

#[test]
fn category_axes_follow_index_order_in_columns_and_horizontal_bars() {
    // Columns: category indices run left to right unless reversed.
    check(&axis(AxisKind::Category, false), true, LineEndKind::Diamond, LineEndKind::Triangle);
    check(&axis(AxisKind::Category, true), true, LineEndKind::Triangle, LineEndKind::Diamond);
    // Horizontal bars: category indices run bottom to top unless reversed.
    check(&axis(AxisKind::Category, false), false, LineEndKind::Triangle, LineEndKind::Diamond);
    check(&axis(AxisKind::Category, true), false, LineEndKind::Diamond, LineEndKind::Triangle);
}

#[test]
fn secondary_value_axes_use_their_own_orientation() {
    let primary = axis(AxisKind::Value, false);
    let secondary = axis(AxisKind::Value, true);
    check(&primary, false, LineEndKind::Triangle, LineEndKind::Diamond);
    check(&secondary, false, LineEndKind::Diamond, LineEndKind::Triangle);
}

#[test]
fn absent_and_undecorated_axes_do_not_gain_or_copy_a_line() {
    let mut axis = Axis::default();
    assert!(axis_line(&axis, false).is_none());
    axis.stroke = Some(Line::solid(Color::from(Rgba::BLACK), 1.75));
    assert!(matches!(axis_line(&axis, false), Some(std::borrow::Cow::Borrowed(_))));
}
