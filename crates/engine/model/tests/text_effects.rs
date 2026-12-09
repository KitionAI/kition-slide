//! DrawingML effect lists replace inherited lists, including explicitly empty lists.

use kition_slide_color::Rgba;
use kition_slide_model::style::{Color, Effects, Glow, RectAlign, Reflection, Shadow};
use kition_slide_model::text::{RunProps, RunPropsExt};

/// Run properties with these effects: an effect list of the run's own when `explicit` or when
/// any effect is set (an empty list clears inherited ones).
fn with(shadow: Option<Shadow>, glow: Option<Glow>, reflection: Option<Reflection>, explicit: bool) -> RunProps {
    let any = shadow.is_some() || glow.is_some() || reflection.is_some();
    RunProps { effects: (explicit || any).then(|| Effects { shadow, glow, reflection, ..Default::default() }), ..Default::default() }
}

fn parent() -> RunProps {
    with(
        Some(Shadow {
            color: Color::from(Rgba::BLACK),
            blur: 3.0,
            distance: 2.0,
            angle: 45.0,
            sx: 1.0,
            sy: 1.0,
            kx: 0.0,
            ky: 0.0,
            align: Some(RectAlign::Center),
            rotate_with_shape: true,
        }),
        Some(Glow { color: Color::from(Rgba::BLACK), size: 4.0 }),
        Some(Reflection { distance: 4.0, ..Default::default() }),
        true,
    )
}

#[test]
fn explicit_empty_effects_survive_multiple_inheritance_levels() {
    let mut layout = with(None, None, None, true);
    layout.inherit(&parent());
    let mut shape = RunProps::default();
    shape.inherit(&layout);
    shape.inherit(&parent());
    let mut run = RunProps::default();
    run.inherit(&shape);
    run.inherit(&parent());
    assert!(run.effects.is_some());
    assert!(run.shadow().is_none());
    assert!(run.glow().is_none());
    assert!(run.reflection().is_none());
}

#[test]
fn absent_effects_inherit_the_complete_parent_list() {
    let mut run = RunProps::default();
    run.inherit(&parent());
    assert_eq!(run, parent());
}

#[test]
fn glow_only_and_legacy_effects_do_not_merge_parent_shadows() {
    for explicit in [false, true] {
        let mut run = with(None, parent().glow().cloned(), None, explicit);
        run.inherit(&parent());
        assert!(run.shadow().is_none());
        assert!(run.reflection().is_none());
        assert_eq!(run.glow(), parent().glow());
        let mut descendant = RunProps::default();
        descendant.inherit(&run);
        descendant.inherit(&parent());
        assert!(descendant.shadow().is_none());
    }
}

#[test]
fn effect_presence_is_backward_compatible_and_serializes_only_when_set() {
    let old: RunProps = serde_json::from_str("{}").unwrap();
    assert!(old.effects.is_none());
    assert!(serde_json::to_value(&old).unwrap().get("effects").is_none());
    let empty = with(None, None, None, true);
    let value = serde_json::to_value(&empty).unwrap();
    assert_eq!(value["effects"], serde_json::json!({}));
    assert_eq!(serde_json::from_value::<RunProps>(value).unwrap(), empty);
}

#[test]
fn reflection_only_effects_replace_the_parent_list() {
    for explicit in [false, true] {
        let mut run = with(None, None, parent().reflection().cloned(), explicit);
        run.inherit(&parent());
        assert!(run.shadow().is_none());
        assert!(run.glow().is_none());
        assert_eq!(run.reflection(), parent().reflection());
        let mut child = RunProps::default();
        child.inherit(&run);
        child.inherit(&parent());
        assert_eq!(child, run);
    }
}

#[test]
fn legacy_reflection_native_defaults_preserve_original_placement() {
    let legacy = r#"{"blur":0,"startAlpha":1,"endAlpha":0,"endPos":1,"distance":0}"#;
    let reflection: Reflection = serde_json::from_str(legacy).unwrap();
    assert_eq!(reflection, Reflection::default());
    assert_eq!(reflection.sy, -1.0);
    assert_eq!(reflection.angle, 90.0);
    assert_eq!(reflection.fade_angle, 90.0);
    assert_eq!(reflection.align, RectAlign::BottomLeft);
    assert!(!reflection.rotate_with_shape);
    let absent: RunProps = serde_json::from_str("{}").unwrap();
    assert!(absent.reflection().is_none());
    assert!(serde_json::to_value(absent).unwrap().get("effects").is_none());
    let authored = with(
        None,
        None,
        Some(Reflection {
            start_pos: 0.15,
            sx: 0.75,
            sy: -0.6,
            angle: 35.0,
            fade_angle: 100.0,
            kx: -12.0,
            ky: 8.0,
            align: RectAlign::TopRight,
            rotate_with_shape: true,
            ..Default::default()
        }),
        false,
    );
    let json = serde_json::to_value(&authored).unwrap();
    assert_eq!(json["effects"]["reflection"]["startPosition"], 0.15);
    assert_eq!(json["effects"]["reflection"]["fadeAngle"], 100.0);
    assert_eq!(serde_json::from_value::<RunProps>(json).unwrap(), authored);
}
