//! Chart text uses the same whole-list effect inheritance as DrawingML runs.

use kition_office_core::stored::RunProps;
use kition_slide_color::Rgba;
use kition_slide_model::chart::{ChartText, ChartTextExt, text_effects};
use kition_slide_model::style::{Color, Effects, Glow};

fn with_effects(effects: Option<Effects>) -> ChartText {
    ChartText { props: RunProps { effects, ..Default::default() }, ..Default::default() }
}

#[test]
fn explicit_empty_and_legacy_nonempty_lists_block_ancestors() {
    let parent = with_effects(text_effects(None, Some(Glow { color: Color::from(Rgba::BLACK), size: 4.0 }), false));
    let mut empty = with_effects(text_effects(None, None, true));
    empty.inherit_effects(&parent);
    assert!(empty.glow().is_none());
    let mut descendant = ChartText::default();
    descendant.inherit_effects(&empty);
    descendant.inherit_effects(&parent);
    assert!(descendant.effects_explicit() && descendant.glow().is_none());
    let mut legacy = parent.clone();
    legacy.inherit_effects(&empty);
    assert_eq!(legacy, parent);
    let mut inherited = ChartText::default();
    inherited.inherit_effects(&parent);
    assert_eq!(inherited, parent);
}

#[test]
fn old_chart_text_defaults_remain_serialization_compatible() {
    let old: ChartText = serde_json::from_str("{}").unwrap();
    let json = serde_json::to_value(&old).unwrap();
    for field in ["shadow", "glow", "effects"] {
        assert!(json.get(field).is_none());
    }
    // An explicit empty effect list is the run's `effects`, empty.
    let empty = with_effects(text_effects(None, None, true));
    let json = serde_json::to_value(&empty).unwrap();
    assert_eq!(json["effects"], serde_json::json!({}));
    assert_eq!(serde_json::from_value::<ChartText>(json).unwrap(), empty);
}
