//! Every command says what it does, and read commands declare what they answer
//! (`kition_kit::testing::check_commands`).
use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

fn sample() -> SlideDocument {
    SlideDocument::open("basic.kslide", include_bytes!("../../../conformance/basic.kslide")).unwrap()
}

#[test]
fn every_command_says_what_it_does() {
    if let Err(problems) = kition_kit::testing::check_commands(&sample().commands(), kition_slide_kit::described::NO_OUTPUT) {
        panic!("{}", problems.join("\n"));
    }
}

/// Parameters a read command needs on `basic.kslide`.
fn sample_params(id: &str) -> Value {
    match id {
        "slide.go" => json!({ "index": 0 }),
        "shape.sites" | "text.get" | "shape.inspect" => json!({ "id": 260 }),
        "text.edit" => json!({ "id": 260 }),
        "media.seek" => json!({ "time": 0 }),
        "file.export" => json!({ "format": "pdf" }),
        _ => json!({}),
    }
}

#[test]
fn every_schema_is_valid() {
    for command in sample().commands() {
        if let Some(schema) = &command.schema {
            kition_kit::schema::validate(schema).unwrap_or_else(|error| panic!("{}: {error}", command.id));
        }
        if let Some(schema) = &command.output_schema {
            kition_kit::schema::validate_output(schema).unwrap_or_else(|error| panic!("{}: {error}", command.id));
        }
    }
}

/// Read commands answer what they declare. A command whose precondition `basic.kslide` lacks (no
/// media, no recovery folder) is left out.
#[test]
fn read_commands_answer_what_they_declare() {
    for command in sample().commands() {
        let Some(output) = command.output_schema.clone() else { continue };
        if command.id.starts_with("media.") || command.id == "file.recovery.list" {
            continue;
        }
        let mut doc = sample();
        // Commands that act on the selection find the sample's text box selected.
        doc.execute("edit.select", json!({ "ids": [260] })).unwrap();
        let mut params = sample_params(&command.id);
        // A command of an existing thread or comment finds one in the sample.
        if command.id == "comment.add" {
            params = json!({ "body": "Look here" });
        } else if command.id.starts_with("comment.")
            && !matches!(command.id.as_str(), "comment.list" | "comment.next" | "comment.previous" | "comment.anchor")
        {
            let thread = doc.execute("comment.add", json!({ "body": "Look here" })).unwrap()["id"].clone();
            let comment = doc.execute("comment.list", json!({})).unwrap()["threads"][0]["comments"][0]["id"].clone();
            params = match command.id.as_str() {
                "comment.reply" => json!({ "id": thread, "body": "Seen" }),
                "comment.edit" => json!({ "id": comment, "body": "Look there" }),
                "comment.place" => json!({ "anchors": [{ "point": { "x": 40, "y": 40 } }] }),
                "comment.move" => json!({ "id": thread, "anchor": { "point": { "x": 40, "y": 40 } } }),
                _ => json!({ "id": thread }),
            };
        }
        let answer = doc.execute(&command.id, params).unwrap_or_else(|error| panic!("{}: {error}", command.id));
        let schema = json!({ "answer": output });
        let answer = serde_json::Map::from_iter([("answer".to_owned(), answer)]);
        if let Err(error) = kition_kit::schema::check_params(&schema, &answer) {
            panic!("{}: {error}", command.id);
        }
    }
}

/// A gradient written as the commands' parameters describe it is taken: the members of a stop, and
/// every `path`. The notation said `pos` where the commands take `position` (problems-1223).
#[test]
fn a_gradient_is_taken_as_it_is_described() {
    let mut described = Vec::new();
    for command in sample().commands() {
        let Some(gradient) = command.schema.as_ref().and_then(|schema| schema.get("gradient")) else { continue };
        let members = &gradient["properties"];
        let stop =
            members["stops"]["items"]["properties"].as_object().unwrap_or_else(|| panic!("{}: a stop is not described: {gradient}", command.id));
        let written = |at: f64| -> Value {
            stop.keys()
                .map(|key| (key.clone(), if key == "color" { json!({ "rgb": "#204060" }) } else { json!(at) }))
                .collect::<serde_json::Map<_, _>>()
                .into()
        };
        let mut gradients = vec![json!({ "stops": [written(0.0), written(1.0)], "angle": 45 })];
        for path in members["path"]["enum"].as_array().unwrap_or_else(|| panic!("{}: `path` is not described: {gradient}", command.id)) {
            gradients.push(json!({ "stops": [written(0.0), written(0.5), written(1.0)], "path": path }));
        }
        for gradient in gradients {
            let mut doc = sample();
            doc.execute("edit.select", json!({ "ids": [260] })).unwrap();
            doc.execute(&command.id, json!({ "gradient": gradient })).unwrap_or_else(|error| panic!("{} {gradient}: {error}", command.id));
        }
        described.push(command.id);
    }
    described.sort();
    assert_eq!(described, ["shape.fill", "slide.background"]);
}

/// Whether a text counts a position from 0 or from 1; `None` when it does not say.
fn counted_from(text: &str) -> Option<u64> {
    let at = text.find("from 0").into_iter().chain(text.find("from 1")).min()?;
    text[at..].strip_prefix("from ")?.get(..1)?.parse().ok()
}

/// Where a position is counted from is said the same by the command and by its parameter, and the
/// first one said is the first place: 0 is refused where the count starts at 1. `section.move` said
/// "from 1" and its `to` "from 0" (problems-1223).
#[test]
fn a_position_is_counted_as_it_is_described() {
    let commands = sample().commands();
    let mut said = std::collections::BTreeMap::new();
    for command in &commands {
        for (key, node) in command.schema.as_ref().and_then(Value::as_object).into_iter().flatten() {
            let parameter = counted_from(node["description"].as_str().unwrap_or_default());
            let mentioned = command.description.split_once(&format!("`{key}` (")).and_then(|(_, rest)| rest.split(')').next());
            let summary = mentioned.and_then(counted_from);
            if let (Some(parameter), Some(summary)) = (parameter, summary) {
                assert_eq!(parameter, summary, "{}: `{key}` is counted from two places: {}", command.id, command.description);
            }
            if let Some(first) = parameter.or(summary) {
                said.insert((command.id.as_str(), key.as_str()), first);
            }
        }
    }

    let mut doc = SlideDocument::create("Order.pptx", 960, 540).unwrap();
    for x in [40, 400] {
        let frame = json!({ "x": x, "y": 40, "width": 200, "height": 60 });
        let id = doc.execute("textBox.insert", json!({ "frame": frame, "text": "Box" })).unwrap()["id"].clone();
        doc.execute("animation.add", json!({ "ids": [id], "effect": "fade" })).unwrap();
    }
    let animated = |doc: &mut SlideDocument, index: usize| doc.execute("animation.get", json!({})).unwrap()[index]["shape"].clone();
    let first = |doc: &mut SlideDocument, list: &str| doc.execute("file.inspect", json!({})).unwrap()[list][0]["id"].clone();
    let last =
        |doc: &mut SlideDocument, list: &str| doc.execute("file.inspect", json!({})).unwrap()[list].as_array().unwrap().last().unwrap()["id"].clone();

    let at = said[&("animation.move", "to")];
    let moved = animated(&mut doc, 1);
    assert_ne!(animated(&mut doc, 0), moved);
    doc.execute("animation.move", json!({ "index": 1, "to": at })).unwrap();
    assert_eq!((at, animated(&mut doc, 0)), (0, moved));

    let at = said[&("slide.new", "at")];
    let new = doc.execute("slide.new", json!({ "at": at })).unwrap()["id"].clone();
    assert_eq!((at, first(&mut doc, "slides")), (1, new));

    let at = said[&("slide.move", "to")];
    let moved = last(&mut doc, "slides");
    doc.execute("slide.move", json!({ "ids": [moved], "to": at })).unwrap();
    assert_eq!((at, first(&mut doc, "slides")), (1, moved));

    for name in ["One", "Two"] {
        doc.execute("section.add", json!({ "name": name })).unwrap();
    }
    let at = said[&("section.move", "to")];
    let moved = last(&mut doc, "sections");
    doc.execute("section.move", json!({ "id": moved, "to": at })).unwrap();
    assert_eq!((at, first(&mut doc, "sections")), (1, moved.clone()));

    for (command, params) in
        [("slide.new", json!({ "at": 0 })), ("slide.move", json!({ "to": 0 })), ("section.move", json!({ "id": moved, "to": 0 }))]
    {
        let refused = doc.execute(command, params).unwrap_err();
        assert!(refused.contains("counted from 1"), "{command}: {refused}");
    }
}
