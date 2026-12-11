//! Slides named as an agent names them (`agent.partIds`): by their id. The tests here name the
//! slide a call works on by its place (`target: {"slide": n}`, a step's `at.part`), which the
//! server refuses; [`call_as`] puts in its place the id of the slide that is at that place in the
//! file when the call is made, as an agent reads it from `slide_inspect` first.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use kition_kits::KitManager;
use kition_kits::tools::{self, CallOptions, KitToolResult};
use serde_json::{Value, json};

/// The ids of the slides of `file`, in order (`slide:<n>`).
pub fn slide_ids(file: &Path) -> Vec<String> {
    let Ok(bytes) = std::fs::read(file) else { return Vec::new() };
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("Deck.pptx");
    kition_slide_engine::cmd::file::open_slide_file(name, &bytes)
        .map(|deck| deck.slides.iter().map(|slide| format!("slide:{}", slide.id.0)).collect())
        .unwrap_or_default()
}

/// `part` (`{"slide": n}` or `{"slideId": n}`) as `{"id": "slide:<n>"}`.
fn named(part: &mut Value, ids: &[String]) {
    let Some(map) = part.as_object_mut() else { return };
    if let Some(n) = map.get("slide").and_then(Value::as_u64) {
        let id = usize::try_from(n).ok().and_then(|n| n.checked_sub(1)).and_then(|at| ids.get(at)).cloned();
        if let Some(id) = id {
            map.remove("slide");
            map.insert("id".into(), json!(id));
        }
    } else if let Some(n) = map.get("slideId").and_then(Value::as_u64) {
        map.remove("slideId");
        map.insert("id".into(), json!(format!("slide:{n}")));
    }
}

/// `input` with its slides named by id: `target`, and each step's `at.part`.
pub fn by_id(workspace: &Path, input: &Value) -> Value {
    let mut input = input.clone();
    let Some(path) = input.get("path").and_then(Value::as_str) else { return input };
    let ids = slide_ids(&workspace.join(path));
    if let Some(target) = input.get_mut("target") {
        named(target, &ids);
    }
    match input.get_mut("steps") {
        Some(Value::Array(steps)) => {
            for step in steps {
                if let Some(part) = step.pointer_mut("/at/part") {
                    named(part, &ids);
                }
            }
        }
        Some(step @ Value::Object(_)) => {
            if let Some(part) = step.pointer_mut("/at/part") {
                named(part, &ids);
            }
        }
        _ => {}
    }
    input
}

/// [`tools::call_as`] with the call's slides named by id ([`by_id`]).
pub async fn call_as(kits: &KitManager, workspace: &Path, name: &str, input: &Value, options: CallOptions, agent: &str) -> Option<KitToolResult> {
    tools::call_as(kits, name, &by_id(workspace, input), options, agent).await
}

/// [`tools::call_as_environment`] with the call's slides named by id ([`by_id`]): the route of the
/// environment (kition-env), which replays object-model operations through `slide_batch`. The kit
/// offers agents no `slide_batch` (no `agent.batch`), so a test's batch goes this way.
pub async fn call_as_environment(
    kits: &KitManager,
    workspace: &Path,
    name: &str,
    input: &Value,
    options: CallOptions,
    agent: &str,
) -> Option<KitToolResult> {
    tools::call_as_environment(kits, name, &by_id(workspace, input), options, agent).await
}
