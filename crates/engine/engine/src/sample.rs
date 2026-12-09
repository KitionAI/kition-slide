//! A sample slide built entirely in code (our own text, shapes and data), for demos, screenshots
//! and tests: `kition-slide --sample`.

use serde_json::{Value, json};

use crate::{Result, Session};

fn run(s: &mut Session, id: &str, p: Value) -> Result<Value> {
    s.execute(id, &p)
}

fn last_id(v: &Value) -> u64 {
    v.get("id").and_then(Value::as_u64).unwrap_or(0)
}

/// Open the sample slide in a new document.
pub fn open_sample(s: &mut Session) -> Result<()> {
    run(s, "file.new", json!({"theme": "Kition Slide"}))?;
    let st = s.doc()?;
    let title = st.current_slide().and_then(|x| x.shapes.first()).map(|x| x.id.0).unwrap_or(0);
    let sub = st.current_slide().and_then(|x| x.shapes.get(1)).map(|x| x.id.0).unwrap_or(0);
    run(s, "text.set", json!({"id": title, "text": "Northern Lights"}))?;
    run(s, "text.set", json!({"id": sub, "text": "A short tour of the aurora — where it comes from, when to look, and how to photograph it"}))?;
    run(s, "slide.notes", json!({"text": "Welcome everyone. This slide file was made in Kition Slide."}))?;
    // Decorative bands on the title slide.
    let b = run(s, "shape.insert", json!({"preset": "rect", "frame": {"x": 0, "y": 470, "width": 960, "height": 70}}))?;
    run(
        s,
        "shape.fill",
        json!({"id": last_id(&b), "gradient": {"stops": [{"position": 0, "color": {"theme": "accent1"}}, {"position": 0.5, "color": {"theme": "accent4"}}, {"position": 1, "color": {"theme": "accent2"}}], "angle": 0}}),
    )?;
    run(s, "shape.line", json!({"id": last_id(&b), "none": true}))?;
    run(s, "shape.rename", json!({"id": last_id(&b), "name": "Aurora Band"}))?;
    run(s, "transition.set", json!({"kind": "fade"}))?;

    // Agenda.
    run(s, "slide.new", json!({"layout": "titleAndContent", "title": "What we'll cover"}))?;
    let body = s.doc()?.current_slide().and_then(|x| x.shapes.get(1)).map(|x| x.id.0).unwrap_or(0);
    run(
        s,
        "text.set",
        json!({"id": body, "text": "The science: solar wind meets the magnetosphere\nWhere and when to see it\n\tHigh latitudes, dark skies, long winter nights\n\tKp index and space-weather forecasts\nPhotographing the aurora\nSafety and etiquette in the field"}),
    )?;
    run(s, "transition.set", json!({"kind": "push", "option": "up"}))?;
    run(s, "edit.select", json!({"ids": [body]}))?;
    run(s, "animation.set", json!({"effect": "fade", "category": "entrance"}))?;
    run(s, "animation.options", json!({"textBuild": "byParagraph"}))?;

    // Section header.
    run(s, "slide.new", json!({"layout": "sectionHeader", "title": "The Science", "body": "Charged particles, magnetic fields and glowing gases"}))?;
    run(s, "slide.background", json!({"color": {"theme": "dark2"}}))?;
    let st = s.doc()?;
    let ids: Vec<u64> = st.current_slide().map(|x| x.shapes.iter().map(|s| s.id.0 as u64).collect()).unwrap_or_default();
    run(s, "edit.select", json!({"ids": ids}))?;
    run(s, "format.color", json!({"color": {"rgb": "#FFFFFF"}}))?;
    run(s, "transition.set", json!({"kind": "wipe", "option": "right"}))?;

    // Process diagram from shapes.
    run(s, "slide.new", json!({"layout": "titleOnly", "title": "From the Sun to your sky"}))?;
    let steps = [("Solar wind", "accent2"), ("Magnetosphere", "accent1"), ("Particles collide", "accent4"), ("Light!", "accent3")];
    let mut prev: Option<u64> = None;
    for (i, (label, color)) in steps.iter().enumerate() {
        let x = 60.0 + i as f64 * 220.0;
        let v = run(
            s,
            "shape.insert",
            json!({"preset": if i == 3 { "star5" } else { "roundRect" }, "frame": {"x": x, "y": 210, "width": 190, "height": 120}, "text": label}),
        )?;
        let id = last_id(&v);
        run(s, "shape.fill", json!({"id": id, "color": {"theme": color}}))?;
        run(s, "shape.line", json!({"id": id, "none": true}))?;
        run(s, "shape.effects", json!({"id": id, "shadow": "bottom"}))?;
        run(s, "edit.select", json!({"ids": [id]}))?;
        run(s, "format.fontSize", json!({"fontSize": 17}))?;
        run(s, "format.bold", json!({"on": true}))?;
        run(s, "animation.add", json!({"effect": "zoom", "category": "entrance", "start": if i == 0 { "onClick" } else { "afterPrevious" }}))?;
        if let Some(p) = prev {
            let _ = p;
            let a = run(s, "shape.insert", json!({"preset": "rightArrow", "frame": {"x": x - 36.0, "y": 255, "width": 32, "height": 30}}))?;
            run(s, "shape.fill", json!({"id": last_id(&a), "color": {"theme": "text2"}}))?;
            run(s, "shape.line", json!({"id": last_id(&a), "none": true}))?;
        }
        prev = Some(id);
    }
    let cap = run(
        s,
        "textBox.insert",
        json!({"frame": {"x": 60, "y": 380, "width": 840, "height": 60}, "text": "Oxygen glows green and red; nitrogen adds blue and purple fringes."}),
    )?;
    run(s, "edit.select", json!({"ids": [last_id(&cap)]}))?;
    run(s, "format.alignCenter", json!({}))?;
    run(s, "format.fontSize", json!({"fontSize": 20}))?;
    run(s, "format.italic", json!({"on": true}))?;
    run(s, "transition.set", json!({"kind": "morph"}))?;

    // Chart.
    run(s, "slide.new", json!({"layout": "titleOnly", "title": "Best months to look (clear nights)"}))?;
    run(
        s,
        "chart.insert",
        json!({"kind": "column", "frame": {"x": 80, "y": 140, "width": 800, "height": 360}, "title": "Average clear, dark nights per month", "categories": ["Sep", "Oct", "Nov", "Dec", "Jan", "Feb", "Mar"], "series": [{"name": "Tromsø", "values": [6, 8, 7, 6, 7, 9, 11]}, {"name": "Fairbanks", "values": [9, 10, 8, 9, 11, 12, 13]}, {"name": "Yellowknife", "values": [8, 11, 9, 10, 12, 13, 14]}]}),
    )?;
    run(s, "transition.set", json!({"kind": "fade"}))?;

    // Table.
    run(s, "slide.new", json!({"layout": "titleOnly", "title": "Camera settings that work"}))?;
    run(
        s,
        "table.insert",
        json!({"rows": 5, "columns": 3, "frame": {"x": 100, "y": 150, "width": 760, "height": 260}, "data": [["Setting", "Faint aurora", "Bright, active aurora"], ["Aperture", "f/1.4 – f/2.8", "f/2.8"], ["Shutter", "8 – 15 s", "1 – 4 s"], ["ISO", "1600 – 3200", "800 – 1600"], ["Focus", "Manual, on a bright star", "Manual, on a bright star"]]}),
    )?;
    run(s, "transition.set", json!({"kind": "cover", "option": "left"}))?;

    // Two content: comparison with shapes.
    run(s, "slide.new", json!({"layout": "twoContent", "title": "Field checklist"}))?;
    let st = s.doc()?;
    let (l, r) =
        st.current_slide().map(|x| (x.shapes.get(1).map(|s| s.id.0).unwrap_or(0), x.shapes.get(2).map(|s| s.id.0).unwrap_or(0))).unwrap_or((0, 0));
    run(s, "text.set", json!({"id": l, "text": "Bring\n\tTripod and spare batteries\n\tHeadlamp with a red mode\n\tWarm layers and a thermos"}))?;
    run(
        s,
        "text.set",
        json!({"id": r, "text": "Remember\n\tCheck the forecast and cloud cover\n\tLet your eyes adapt for 20 minutes\n\tLeave no trace"}),
    )?;
    run(s, "transition.set", json!({"kind": "split"}))?;

    // Closing.
    run(s, "slide.new", json!({"layout": "title", "title": "Clear skies!", "body": "Made with Kition Slide — free and open source"}))?;
    let moon = run(s, "shape.insert", json!({"preset": "moon", "frame": {"x": 820, "y": 40, "width": 80, "height": 120}}))?;
    run(s, "shape.fill", json!({"id": last_id(&moon), "color": {"theme": "accent6"}}))?;
    run(s, "shape.line", json!({"id": last_id(&moon), "none": true}))?;
    run(s, "shape.effects", json!({"id": last_id(&moon), "glow": {"color": {"theme": "accent6"}, "size": 10}}))?;
    run(s, "transition.set", json!({"kind": "fade"}))?;

    for (name, at) in [("Introduction", 0), ("Science", 2), ("In the Field", 5)] {
        let slide = s.doc()?.doc.slides.get(at).map(|slide| crate::cmd::inspect::slide_tool_id(slide.id));
        run(s, "section.add", json!({"name": name, "slide": slide}))?;
    }
    run(s, "slide.go", json!({"index": 0}))?;
    run(s, "edit.deselectAll", json!({}))?;
    run(s, "edit.deselectAll", json!({}))?;
    // The sample opens clean: no undo history, not dirty.
    if let Some(st) = s.active_mut() {
        st.history.undo.clear();
        st.history.redo.clear();
        st.saved_doc = st.doc.clone();
        st.title = "Northern Lights".into();
    }
    Ok(())
}
