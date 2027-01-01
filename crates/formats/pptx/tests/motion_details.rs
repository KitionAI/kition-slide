//! What a `.pptx` says of a slide's transition and animations beyond what the animation list and the
//! transition hold stays with them: after an edit of something else, and in a file saved again.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{repack, text};
use kition_slide_engine::Session;
use kition_slide_engine::cmd::base64_encode;
use serde_json::{Value, json};

const SLIDE: &str = "ppt/slides/slide1.xml";

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn save(s: &Session) -> Vec<u8> {
    kition_slide_pptx::export(&s.doc().unwrap().doc).expect("export")
}

fn open(bytes: &[u8]) -> Session {
    let mut s = Session::new();
    run(&mut s, "file.openBytes", json!({ "name": "Deck.pptx", "data": base64_encode(bytes) }));
    s
}

fn animations(s: &mut Session) -> Vec<Value> {
    run(s, "animation.get", json!({})).as_array().cloned().unwrap()
}

/// A deck of `n` text boxes ("Box 1"…), and their ids.
fn boxes(n: usize) -> (Session, Vec<Value>) {
    let mut s = Session::new();
    run(&mut s, "file.new", json!({}));
    let ids = (0..n)
        .map(|i| {
            let frame = json!({ "x": 40 + 150 * i, "y": 40, "width": 120, "height": 60 });
            run(&mut s, "textBox.insert", json!({ "frame": frame, "text": format!("Box {}", i + 1) }))["id"].clone()
        })
        .collect();
    (s, ids)
}

/// `bytes` with `xml` put after the first slide's colour map, where its transition and timing go.
fn with_motion(bytes: &[u8], xml: &str) -> Vec<u8> {
    repack(bytes, |parts| {
        for (name, data) in parts.iter_mut().filter(|(name, _)| name == SLIDE) {
            let slide = String::from_utf8(data.clone()).unwrap();
            assert_eq!(slide.matches("</p:clrMapOvr>").count(), 1, "{name}");
            *data = slide.replace("</p:clrMapOvr>", &format!("</p:clrMapOvr>{xml}")).into_bytes();
        }
    })
}

/// An effect's time node as another program writes it.
fn effect(id: u32, attrs: &str, node: &str, does: &str) -> String {
    format!(
        r#"<p:par><p:cTn id="{id}" {attrs} fill="hold" grpId="0" nodeType="{node}"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst>{does}</p:childTnLst></p:cTn></p:par>"#
    )
}

/// A slide's timing, each of `clicks` a click of its main sequence, `builds` its build list.
fn timing(clicks: &[String], builds: &str) -> String {
    let clicks: String = clicks
        .iter()
        .enumerate()
        .map(|(i, effects)| {
            format!(
                r#"<p:par><p:cTn id="{}" fill="hold"><p:stCondLst><p:cond delay="indefinite"/></p:stCondLst><p:childTnLst><p:par><p:cTn id="{}" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst>{effects}</p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par>"#,
                900 + 2 * i,
                901 + 2 * i
            )
        })
        .collect();
    format!(
        r#"<p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" restart="never" nodeType="tmRoot"><p:childTnLst><p:seq concurrent="1" nextAc="seek"><p:cTn id="2" dur="indefinite" nodeType="mainSeq"><p:childTnLst>{clicks}</p:childTnLst></p:cTn><p:prevCondLst><p:cond evt="onPrev" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:prevCondLst><p:nextCondLst><p:cond evt="onNext" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:nextCondLst></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst><p:bldLst>{builds}</p:bldLst></p:timing>"#
    )
}

/// A property from `from` to its own value, in `dur` ms: keyframes with a formula no animation holds.
fn moves(id: u32, spid: &Value, paragraph: Option<u32>, dur: u32, from: &str) -> String {
    let target = match paragraph {
        Some(p) => format!(r#"<p:spTgt spid="{spid}"><p:txEl><p:pRg st="{p}" end="{p}"/></p:txEl></p:spTgt>"#),
        None => format!(r#"<p:spTgt spid="{spid}"/>"#),
    };
    format!(
        r##"<p:anim calcmode="lin" valueType="num"><p:cBhvr additive="base"><p:cTn id="{id}" dur="{dur}" fill="hold"/><p:tgtEl>{target}</p:tgtEl><p:attrNameLst><p:attrName>ppt_y</p:attrName></p:attrNameLst></p:cBhvr><p:tavLst><p:tav tm="0"><p:val><p:strVal val="{from}"/></p:val></p:tav><p:tav tm="100000"><p:val><p:strVal val="#ppt_y"/></p:val></p:tav></p:tavLst></p:anim>"##
    )
}

const FLY: &str = r#"presetID="2" presetClass="entr" presetSubtype="4""#;
const ONE: &str = "1+#ppt_h/2+0.0123";
const TWO: &str = "1+#ppt_h/2+0.0456";

/// Three boxes that fly in, one a click: the first two and a half times and by a formula of its own,
/// the second by another formula, the third as Kition writes it.
fn three_flying() -> (Session, Vec<Value>) {
    let (mut s, ids) = boxes(3);
    let fly =
        |id: u32, attrs: &str, spid: &Value, from: &str| effect(id, &format!("{FLY} {attrs}"), "clickEffect", &moves(id + 1, spid, None, 500, from));
    let builds: String = ids.iter().map(|id| format!(r#"<p:bldP spid="{id}" grpId="0" animBg="1"/>"#)).collect();
    let clicks = [fly(10, r#"repeatCount="2500""#, &ids[0], ONE), fly(20, "", &ids[1], TWO), fly(30, "", &ids[2], "1+#ppt_h/2")];
    s = open(&with_motion(&save(&s), &timing(&clicks, &builds)));
    let got = animations(&mut s);
    assert_eq!(got.len(), 3);
    assert_eq!((got[0]["effect"].as_str(), got[0]["repeat"].as_u64()), (Some("fly"), Some(3)), "two and a half times is read as three");
    (s, ids)
}

/// The time nodes of the slide's effects, in order.
fn effects(xml: &str) -> Vec<String> {
    xml.split("<p:par><p:cTn ").filter(|part| part.contains("presetClass")).map(|part| part.to_string()).collect()
}

/// The details of the three boxes' effects: each formula with the shape it moves, and the repeats.
fn details(s: &Session, ids: &[Value]) -> (bool, bool, bool) {
    let xml = text(&save(s), SLIDE);
    let of = |formula: &str, id: &Value| effects(&xml).iter().any(|e| e.contains(formula) && e.contains(&format!(r#"spid="{id}""#)));
    (of(ONE, &ids[0]), of(TWO, &ids[1]), xml.contains(r#"repeatCount="2500""#))
}

#[test]
fn editing_one_animation_keeps_the_others_details() {
    let all = (true, true, true);
    let edits: [(&str, Value, (bool, bool, bool)); 9] = [
        ("animation.timing", json!({ "index": 2, "duration": 900 }), all),
        ("animation.options", json!({ "index": 2, "option": "left" }), all),
        ("animation.move", json!({ "index": 2, "to": 0 }), all),
        ("animation.move", json!({ "index": 0, "to": 2 }), all),
        ("animation.remove", json!({ "index": 2 }), all),
        ("animation.add", json!({ "effect": "fade", "ids": ["second"] }), all),
        // What starts an animation, and how long it waits, is not its effect.
        ("animation.timing", json!({ "index": 0, "start": "withPrevious", "delay": 250 }), all),
        ("animation.timing", json!({ "index": 1, "trigger": "third" }), all),
        ("animation.remove", json!({ "index": 1 }), (true, false, true)),
    ];
    for (id, mut params, expected) in edits {
        let (mut s, ids) = three_flying();
        assert_eq!(details(&s, &ids), all, "as read");
        for (key, name, box_) in [("trigger", "third", 2), ("ids", "second", 1)] {
            if params.get(key).is_some_and(|v| v == name || v[0] == name) {
                params[key] = if key == "ids" { json!([ids[box_]]) } else { ids[box_].clone() };
            }
        }
        run(&mut s, id, params.clone());
        let now = animations(&mut s);
        assert_eq!(details(&s, &ids), expected, "{id} {params}");
        let mut again = open(&save(&s));
        assert_eq!(animations(&mut again), now, "{id} {params}: opened again");
        // And after another edit of the same kind, of a file saved and opened.
        run(&mut again, "animation.timing", json!({ "index": now.len() - 1, "delay": 40 }));
        let kept = details(&again, &ids);
        assert_eq!(kept, expected, "{id} {params}: and then another");
    }
}

#[test]
fn an_animations_own_repeat_stays_until_it_is_set() {
    let (mut s, ids) = three_flying();
    run(&mut s, "animation.timing", json!({ "index": 0, "duration": 900 }));
    assert_eq!(details(&s, &ids), (false, true, true), "its effect is another now, its repeats are the file's");
    run(&mut s, "animation.options", json!({ "index": 0, "smoothEnd": 0.5 }));
    assert_eq!(details(&s, &ids), (false, true, true));
    // Three is what the animation already said, and now means.
    let before = animations(&mut s);
    run(&mut s, "animation.timing", json!({ "index": 0, "repeat": 3 }));
    assert_eq!(animations(&mut s), before);
    let xml = text(&save(&s), SLIDE);
    assert!(xml.contains(r#"repeatCount="3000""#) && !xml.contains("2500"), "{xml}");
}

/// A page whose animation has a sound keeps its details too: the sound is the animation's.
#[test]
fn a_page_with_a_sound_keeps_its_details() {
    let (mut s, ids) = three_flying();
    run(&mut s, "animation.sound", json!({ "index": 2, "sound": "chime" }));
    assert_eq!(details(&s, &ids), (true, true, true));
    let mut s = open(&save(&s));
    assert_eq!(details(&s, &ids), (true, true, true), "saved unchanged");
    run(&mut s, "animation.sound", json!({ "index": 0, "sound": "click" }));
    run(&mut s, "animation.timing", json!({ "index": 2, "duration": 700 }));
    assert_eq!(details(&s, &ids), (true, true, true));
    let mut again = open(&save(&s));
    let sounds: Vec<bool> = animations(&mut again).iter().map(|a| a["sound"].is_u64()).collect();
    assert_eq!(sounds, [true, false, true]);
    run(&mut again, "animation.sound", json!({ "index": 0, "sound": null }));
    assert_eq!(details(&again, &ids), (true, true, true));
    let xml = text(&save(&again), SLIDE);
    assert_eq!((xml.matches("<p:sndTgt").count(), xml.matches("<p:sndTgt r:embed=").count()), (1, 1), "{xml}");
}

/// So does one where an effect bounces, which a file says behind a choice.
#[test]
fn a_page_with_a_bounce_keeps_its_details() {
    let (mut s, ids) = three_flying();
    run(&mut s, "animation.options", json!({ "index": 2, "bounceEnd": 0.5 }));
    let mut s = open(&save(&s));
    run(&mut s, "animation.timing", json!({ "index": 2, "delay": 100 }));
    assert_eq!(animations(&mut s)[2]["bounceEnd"], 0.5);
    let xml = text(&save(&s), SLIDE);
    let (choice, fallback) = xml.split_once("<mc:Fallback><p:timing").expect("a tree for each");
    for (tree, bounces) in [(choice, true), (fallback, false)] {
        assert!(tree.contains(ONE) && tree.contains(TWO) && tree.contains(r#"repeatCount="2500""#), "{tree}");
        assert_eq!(tree.contains("ounceEnd="), bounces);
    }
    assert_eq!(details(&s, &ids), (true, true, true));
}

/// A list of effects, and the numbers of its time nodes: what a tree written again names stays whole.
#[test]
fn a_tree_written_again_numbers_its_nodes_once() {
    let (mut s, _) = three_flying();
    run(&mut s, "animation.options", json!({ "index": 1, "after": "hide" }));
    run(&mut s, "animation.move", json!({ "index": 1, "to": 2 }));
    run(&mut s, "animation.timing", json!({ "index": 0, "delay": 20 }));
    let xml = text(&save(&s), SLIDE);
    let mut ids: Vec<&str> = xml.split("<p:cTn id=\"").skip(1).filter_map(|rest| rest.split('"').next()).collect();
    let named: Vec<&str> = xml.split("<p:tn val=\"").skip(1).filter_map(|rest| rest.split('"').next()).collect();
    assert!(!named.is_empty() && named.iter().all(|id| ids.contains(id)), "{named:?} of {ids:?}");
    let count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), count, "each its own");
}

#[test]
fn a_new_paragraph_is_animated_in_the_file() {
    let (mut s, ids) = boxes(2);
    run(&mut s, "text.set", json!({ "id": ids[0], "text": "One\nTwo" }));
    let para = |id: u32, p: u32, node: &str| effect(id, FLY, node, &moves(id + 1, &ids[0], Some(p), 500, ONE));
    let builds = format!(r#"<p:bldP spid="{}" grpId="0" build="p" bldLvl="2"/>"#, ids[0]);
    // The second paragraph comes with the first.
    let both = para(10, 0, "clickEffect") + &para(20, 1, "withEffect");
    let mut s = open(&with_motion(&save(&s), &timing(&[both], &builds)));
    let read = animations(&mut s);
    assert_eq!((read.len(), read[0]["textBuild"].as_str()), (1, Some("byParagraph")));
    run(&mut s, "text.set", json!({ "id": ids[0], "text": "One\nTwo\nThree" }));
    assert_eq!(animations(&mut s), read);
    let xml = text(&save(&s), SLIDE);
    let played = effects(&xml);
    let of = |p: u32| played.iter().filter(|e| e.contains(&format!(r#"<p:pRg st="{p}" end="{p}"/>"#))).collect::<Vec<_>>();
    assert_eq!([of(0).len(), of(1).len(), of(2).len()], [1, 1, 1], "{xml}");
    assert!(of(0)[0].contains(ONE) && of(1)[0].contains(ONE) && of(1)[0].contains("withEffect"), "the others as they were: {xml}");
    assert!(xml.contains(r#"build="p" bldLvl="2""#), "{xml}");
    // Taken away again, no effect names it.
    run(&mut s, "text.set", json!({ "id": ids[0], "text": "One" }));
    let xml = text(&save(&s), SLIDE);
    assert_eq!((effects(&xml).len(), xml.matches("<p:pRg ").count() > 0), (1, true), "{xml}");
    assert!(!xml.contains(r#"st="1""#) && !xml.contains(r#"st="2""#), "{xml}");
}

/// An effect that turns a colour, as a file has it.
fn colours(id: u32, attrs: &str, spid: &Value, time: &str, to: &str) -> String {
    let does = format!(
        r#"<p:animClr clrSpc="rgb" dir="cw"><p:cBhvr><p:cTn id="{}" {time}/><p:tgtEl><p:spTgt spid="{spid}"/></p:tgtEl><p:attrNameLst><p:attrName>fillcolor</p:attrName></p:attrNameLst></p:cBhvr><p:to><a:srgbClr val="{to}"/></p:to></p:animClr>"#,
        id + 1
    );
    effect(id, attrs, "clickEffect", &does)
}

#[test]
fn a_colour_pulse_keeps_its_colour() {
    let (mut s, ids) = boxes(1);
    run(&mut s, "animation.add", json!({ "ids": [ids[0]], "effect": "colorPulse", "duration": 501 }));
    run(&mut s, "animation.options", json!({ "index": 0, "color": { "rgb": "#C02040" } }));
    let set = animations(&mut s);
    assert_eq!((set[0]["color"].clone(), set[0]["duration"].as_u64()), (json!({ "rgb": "#C02040" }), Some(501)));
    let bytes = save(&s);
    assert_eq!(animations(&mut open(&bytes)), set, "saved and opened again");
    let xml = text(&bytes, SLIDE);
    assert!(xml.contains("<p:animClr") && xml.contains(r#"<p:to><a:srgbClr val="C02040"/></p:to>"#) && !xml.contains("<p:animScale"), "{xml}");
    // One of another program: there in a quarter of a second, and back.
    let (s, ids) = boxes(1);
    let pulse = colours(10, r#"presetID="27" presetClass="emph" presetSubtype="0""#, &ids[0], r#"dur="250" autoRev="1" fill="remove""#, "204080");
    let mut s = open(&with_motion(&save(&s), &timing(&[pulse], "")));
    let read = animations(&mut s)[0].clone();
    assert_eq!((read["effect"].as_str(), read["duration"].as_u64(), &read["color"]), (Some("colorPulse"), Some(500), &json!({ "rgb": "#204080" })));
    run(&mut s, "animation.timing", json!({ "index": 0, "duration": 800 }));
    let now = animations(&mut open(&save(&s)))[0].clone();
    assert_eq!((now["duration"].as_u64(), &now["color"]), (Some(800), &json!({ "rgb": "#204080" })));
}

#[test]
fn a_target_colour_survives_a_new_duration() {
    for (name, preset) in [("complementaryColor", 21), ("darken", 25), ("lighten", 30)] {
        let (s, ids) = boxes(1);
        let attrs = format!(r#"presetID="{preset}" presetClass="emph" presetSubtype="0""#);
        let turn = colours(10, &attrs, &ids[0], r#"dur="500" fill="hold""#, "204080");
        let mut s = open(&with_motion(&save(&s), &timing(&[turn], "")));
        let read = animations(&mut s)[0].clone();
        assert_eq!((read["effect"].as_str(), &read["color"]), (Some(name), &json!({ "rgb": "#204080" })));
        run(&mut s, "animation.timing", json!({ "index": 0, "duration": 900 }));
        assert_eq!(animations(&mut s)[0]["color"], json!({ "rgb": "#204080" }), "{name}");
        let bytes = save(&s);
        let xml = text(&bytes, SLIDE);
        assert!(xml.contains(r#"<p:to><a:srgbClr val="204080"/></p:to>"#) && !xml.contains("<p:by>"), "{name}: {xml}");
        assert_eq!(animations(&mut open(&bytes)), animations(&mut s), "{name}");
    }
}

/// The first slide's transition as it is stored.
fn transition(s: &mut Session) -> Value {
    serde_json::to_value(&s.doc().unwrap().doc.slides[0].transition).unwrap()
}

#[test]
fn a_transitions_details_survive_its_timing() {
    let clock = r#"<p:transition spd="slow" advTm="3000"><p:wheel spokes="8"/></p:transition>"#;
    let stop = r#"<p:transition spd="med"><p:push dir="u"/><p:sndAc><p:endSnd/></p:sndAc></p:transition>"#;
    let only_stop = r#"<p:transition><p:sndAc><p:endSnd/></p:sndAc></p:transition>"#;
    for (said, detail) in
        [(clock, r#"<p:wheel spokes="8"/>"#), (stop, "<p:sndAc><p:endSnd/></p:sndAc>"), (only_stop, "<p:sndAc><p:endSnd/></p:sndAc>")]
    {
        let (s, _) = boxes(1);
        let mut s = open(&with_motion(&save(&s), said));
        let has = |s: &Session| text(&save(s), SLIDE).matches(detail).count();
        // Once for the programs that know a transition's time, once for the others.
        assert_eq!(has(&s), 2, "as read: {detail}");
        run(&mut s, "transition.timing", json!({ "duration": 1300, "advanceAfter": 4000 }));
        let xml = text(&save(&s), SLIDE);
        assert!(xml.contains(r#"advTm="4000""#), "{xml}");
        assert_eq!(has(&s), 2, "{detail}: {xml}");
        // The kit's own file has it too.
        let kept = run(&mut s, "file.saveBytes", json!({ "format": "kslide" }));
        let mut again = Session::new();
        run(&mut again, "file.openBytes", json!({ "name": "Deck.kslide", "data": kept["data"] }));
        assert_eq!(has(&again), 2, "{detail}");
        assert_eq!(transition(&mut again), transition(&mut s));
        // Another effect is another effect.
        run(&mut s, "transition.set", json!({ "kind": "clock", "option": "wedge" }));
        assert!(!text(&save(&s), SLIDE).contains("spokes="));
    }
}

#[test]
fn a_transitions_sound_goes_on_looping() {
    let (mut s, _) = boxes(1);
    run(&mut s, "transition.set", json!({ "kind": "push", "option": "up" }));
    run(&mut s, "transition.sound", json!({ "sound": "chime" }));
    let bytes = repack(&save(&s), |parts| {
        for (_, data) in parts.iter_mut().filter(|(name, _)| name == SLIDE) {
            *data = String::from_utf8(data.clone()).unwrap().replace("<p:stSnd>", r#"<p:stSnd loop="1">"#).into_bytes();
        }
    });
    let mut s = open(&bytes);
    run(&mut s, "transition.timing", json!({ "duration": 1300 }));
    run(&mut s, "transition.options", json!({ "option": "left" }));
    let bytes = save(&s);
    let xml = text(&bytes, SLIDE);
    assert_eq!(xml.matches(r#"<p:stSnd loop="1"><p:snd r:embed="#).count(), 2, "{xml}");
    assert!(xml.contains(r#"<p:push dir="l"/>"#), "{xml}");
    assert!(open(&bytes).doc().unwrap().doc.slides[0].transition.as_ref().unwrap().sound.is_some());
    // Another sound, or none, is not that one.
    run(&mut s, "transition.sound", json!({ "sound": null }));
    assert!(!text(&save(&s), SLIDE).contains("sndAc"));
}

#[test]
fn hidden_media_controls_are_saved() {
    let (mut s, _) = boxes(1);
    for shown in [false, true] {
        run(&mut s, "show.setup", json!({ "showMediaControls": shown }));
        let bytes = save(&s);
        let show = open(&bytes).doc().unwrap().doc.show.clone();
        assert_eq!(show.show_media_controls, shown, "{}", text(&bytes, "ppt/presProps.xml"));
    }
}

#[test]
fn a_diagonal_wipe_round_trips() {
    for (word, code) in [("upLeft", "lu"), ("upRight", "ru"), ("downLeft", "ld"), ("downRight", "rd")] {
        let (mut s, ids) = boxes(1);
        run(&mut s, "transition.set", json!({ "kind": "wipe", "option": word }));
        // The Strips animation is another thing, with its own element.
        run(&mut s, "animation.add", json!({ "ids": [ids[0]], "effect": "strips", "option": word }));
        let (wipe, strips) = (transition(&mut s), animations(&mut s));
        let bytes = save(&s);
        let xml = text(&bytes, SLIDE);
        assert!(xml.contains(&format!(r#"<p:strips dir="{code}"/>"#)) && xml.contains(&format!(r#"filter="strips({word})""#)), "{xml}");
        let mut again = open(&bytes);
        assert_eq!((transition(&mut again), animations(&mut again)), (wipe, strips), "{word}");
        // From a file of another program, which leaves out the direction it is without.
        let (s, _) = boxes(1);
        let said = if code == "lu" { "<p:strips/>".to_string() } else { format!(r#"<p:strips dir="{code}"/>"#) };
        let mut s = open(&with_motion(&save(&s), &format!(r#"<p:transition spd="med">{said}</p:transition>"#)));
        let read = transition(&mut s);
        assert_eq!((read["kind"].as_str(), read["option"].as_str(), read["duration"].as_u64()), (Some("wipe"), Some(word), Some(750)));
        assert!(text(&save(&s), SLIDE).contains(&said));
    }
}

#[test]
fn after_previous_waits_for_the_way_back() {
    // When each group of a click's effects starts: the delay of its time node.
    let waits = |s: &Session| -> Vec<u64> {
        let xml = text(&save(s), SLIDE);
        let nodes = xml.split(r#"<p:cTn id=""#).skip(1).filter_map(|node| node.split_once('"'));
        let groups = nodes.filter_map(|(_, rest)| rest.strip_prefix(r#" fill="hold"><p:stCondLst><p:cond delay=""#));
        groups.filter_map(|rest| rest.split('"').next()?.parse().ok()).collect()
    };
    let (mut s, ids) = boxes(2);
    run(&mut s, "animation.add", json!({ "ids": [ids[0]], "effect": "spin", "duration": 1000, "delay": 100 }));
    run(&mut s, "animation.add", json!({ "ids": [ids[1]], "effect": "fade", "start": "afterPrevious", "duration": 500 }));
    assert_eq!(waits(&s), [0, 1100]);
    run(&mut s, "animation.options", json!({ "index": 0, "autoReverse": true }));
    assert_eq!(waits(&s), [0, 2100], "there and back");
    run(&mut s, "animation.timing", json!({ "index": 0, "repeat": 3 }));
    assert_eq!(waits(&s), [0, 6100]);
    // A text letter by letter ends with its last one: "Box 1" has four.
    run(&mut s, "animation.options", json!({ "index": 0, "autoReverse": false, "textBuild": "byLetter" }));
    run(&mut s, "animation.timing", json!({ "index": 0, "repeat": 1 }));
    assert_eq!(waits(&s), [0, 100 + 1000 + 3 * 100]);
}

/// Float In and Float Out are two presets each: one rises into its place or sinks out of it, the other
/// comes from above or rises away. Each is written, and read, as what the object does.
#[test]
fn a_float_goes_where_it_says() {
    for (effect_id, option, class, preset, far) in [
        ("float", "up", "entr", 42, "#ppt_y+.1"),
        ("float", "down", "entr", 47, "#ppt_y-.1"),
        ("floatOut", "down", "exit", 42, "#ppt_y+.1"),
        ("floatOut", "up", "exit", 47, "#ppt_y-.1"),
    ] {
        let says = |xml: &str| {
            let (preset, place) = (format!(r#"presetID="{preset}" presetClass="{class}""#), format!(r#"<p:strVal val="{far}"/>"#));
            assert!(xml.contains(&preset) && xml.contains(&place), "{effect_id} {option}: {xml}");
        };
        let (mut s, ids) = boxes(1);
        run(&mut s, "animation.add", json!({ "ids": [ids[0]], "effect": effect_id, "option": option }));
        let bytes = save(&s);
        says(&text(&bytes, SLIDE));
        let mut again = open(&bytes);
        assert_eq!(animations(&mut again), animations(&mut s), "{effect_id} {option}");

        // And from a file of another program, before and after a change of it.
        let (s, ids) = boxes(1);
        let id = &ids[0];
        let target = format!(r#"<p:tgtEl><p:spTgt spid="{id}"/></p:tgtEl>"#);
        let (from, to) = if class == "entr" { (far, "#ppt_y") } else { ("ppt_y", far) };
        let does = format!(
            r#"<p:set><p:cBhvr><p:cTn id="20" dur="1" fill="hold"/>{target}<p:attrNameLst><p:attrName>style.visibility</p:attrName></p:attrNameLst></p:cBhvr><p:to><p:strVal val="{}"/></p:to></p:set><p:animEffect transition="{}" filter="fade"><p:cBhvr><p:cTn id="21" dur="1000"/>{target}</p:cBhvr></p:animEffect><p:anim calcmode="lin" valueType="num"><p:cBhvr><p:cTn id="22" dur="1000" fill="hold"/>{target}<p:attrNameLst><p:attrName>ppt_y</p:attrName></p:attrNameLst></p:cBhvr><p:tavLst><p:tav tm="0"><p:val><p:strVal val="{from}"/></p:val></p:tav><p:tav tm="100000"><p:val><p:strVal val="{to}"/></p:val></p:tav></p:tavLst></p:anim>"#,
            if class == "entr" { "visible" } else { "hidden" },
            if class == "entr" { "in" } else { "out" },
        );
        let click = effect(10, &format!(r#"presetID="{preset}" presetClass="{class}" presetSubtype="0""#), "clickEffect", &does);
        let mut s = open(&with_motion(&save(&s), &timing(&[click], "")));
        let read = animations(&mut s);
        assert_eq!((read[0]["effect"].as_str(), read[0]["option"].as_str()), (Some(effect_id), Some(option)), "{read:?}");
        run(&mut s, "animation.timing", json!({ "index": 0, "duration": 600 }));
        says(&text(&save(&s), SLIDE));
    }
}

/// A motion path in a file is its line: each direction of each of them goes where it went.
#[test]
fn every_path_goes_the_same_way_in_the_file() {
    let (mut s, ids) = boxes(1);
    let mut wanted = Vec::new();
    for (effect, _, class, _, _, options) in kition_slide_model::anim::ANIMATIONS {
        for option in options.iter().filter(|_| *class == kition_slide_model::anim::AnimClass::Path) {
            run(&mut s, "animation.add", json!({ "ids": [ids[0]], "effect": effect, "option": option }));
            wanted.push(format!("{effect} {option}"));
        }
    }
    let paths = |s: &Session| -> Vec<String> { s.doc().unwrap().doc.slides[0].animations.iter().map(|a| a.path.clone().unwrap()).collect() };
    let before = paths(&s);
    assert!(before.len() > 8 && before.len() == wanted.len(), "{wanted:?}");
    let different: std::collections::HashSet<_> = before.iter().collect();
    assert_eq!(different.len(), before.len(), "each goes its own way");
    assert_eq!(paths(&open(&save(&s))), before, "{wanted:?}");
}
