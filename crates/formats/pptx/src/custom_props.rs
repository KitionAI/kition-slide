//! The custom document properties part (`docProps/custom.xml`) and the document properties'
//! `custom` members (`KitCommon` CM-P1): a property's name and its value as a string, a number, a
//! boolean or a date. What the part types more finely (an `i4` beside an `r8`, a vector, a blob) is
//! the part as read, kept beside them (`SlideFile::custom_props`) and written back while the
//! properties are still what it says.

use std::collections::BTreeMap;

use kition_slide_model::PropValue;

use crate::xml::{A, W};

const NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/custom-properties";
const NS_VT: &str = "http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes";
/// The format id every custom property carries (`FMTID_UserDefinedProperties`).
const FMTID: &str = "{D5CDD505-2E9C-101B-9397-08002B2CF9AE}";
/// Most custom properties read.
const MAX_PROPERTIES: usize = 10_000;

/// The properties a custom properties part holds, by name: those whose value is a string, a
/// number, a boolean or a date (the others are left to the kept part).
pub fn read(xml: &str) -> BTreeMap<String, PropValue> {
    let mut out = BTreeMap::new();
    let Ok(doc) = crate::xml::parse(xml.as_bytes()) else { return out };
    for property in doc.root.children_named("property").take(MAX_PROPERTIES) {
        let Some(name) = property.attr("name").filter(|n| !n.is_empty()) else { continue };
        let Some(value) = property.elements().next() else { continue };
        let text = value.text();
        let parsed = match value.local() {
            "lpwstr" | "lpstr" | "bstr" => Some(PropValue::Text(text)),
            "i1" | "i2" | "i4" | "i8" | "int" | "ui1" | "ui2" | "ui4" | "ui8" | "uint" | "r4" | "r8" | "decimal" => {
                text.trim().parse::<f64>().ok().filter(|n| n.is_finite()).map(PropValue::Number)
            }
            "bool" => match text.trim() {
                "true" | "1" => Some(PropValue::Bool(true)),
                "false" | "0" => Some(PropValue::Bool(false)),
                _ => None,
            },
            "filetime" | "date" => Some(PropValue::Date(text.trim().to_string())),
            _ => None,
        };
        if let Some(v) = parsed {
            out.insert(name.to_string(), v);
        }
    }
    out
}

/// The custom properties part to write for `custom`: the part as read (`kept`) while it still
/// says `custom`, else a part written from `custom`; `None` when there are none.
pub fn write(custom: &BTreeMap<String, PropValue>, kept: Option<&str>) -> Option<String> {
    if let Some(kept) = kept.filter(|k| !k.is_empty())
        && read(kept) == *custom
    {
        return Some(kept.to_string());
    }
    if custom.is_empty() {
        return None;
    }
    let mut w = W::new();
    w.open("Properties", A::new().a("xmlns", NS).a("xmlns:vt", NS_VT));
    for (i, (name, value)) in custom.iter().enumerate() {
        w.open("property", A::new().a("fmtid", FMTID).a("pid", i + 2).a("name", name));
        match value {
            PropValue::Text(text) => w.elt("vt:lpwstr", text),
            PropValue::Number(n) if n.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(n) => {
                w.elt("vt:i4", &(*n as i32).to_string())
            }
            PropValue::Number(n) => w.elt("vt:r8", &n.to_string()),
            PropValue::Bool(b) => w.elt("vt:bool", if *b { "true" } else { "false" }),
            PropValue::Date(date) => w.elt("vt:filetime", date),
        }
        w.close("property");
    }
    w.close("Properties");
    String::from_utf8(w.finish()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PART: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/custom-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"><property fmtid="{D5CDD505-2E9C-101B-9397-08002B2CF9AE}" pid="2" name="Project"><vt:lpwstr>Synthetic</vt:lpwstr></property><property fmtid="{D5CDD505-2E9C-101B-9397-08002B2CF9AE}" pid="3" name="Count"><vt:i4>3</vt:i4></property><property fmtid="{D5CDD505-2E9C-101B-9397-08002B2CF9AE}" pid="4" name="Final"><vt:bool>true</vt:bool></property><property fmtid="{D5CDD505-2E9C-101B-9397-08002B2CF9AE}" pid="5" name="Due"><vt:filetime>2026-12-05T09:30:00Z</vt:filetime></property></Properties>"#;

    #[test]
    fn custom_properties_read_as_typed_values_and_the_part_is_kept_while_they_match() {
        let custom = read(PART);
        assert_eq!(custom.get("Project"), Some(&PropValue::Text("Synthetic".into())));
        assert_eq!(custom.get("Count"), Some(&PropValue::Number(3.0)));
        assert_eq!(custom.get("Final"), Some(&PropValue::Bool(true)));
        assert_eq!(custom.get("Due"), Some(&PropValue::Date("2026-12-05T09:30:00Z".into())));
        assert_eq!(write(&custom, Some(PART)).as_deref(), Some(PART), "unchanged: the part as read");
        let mut changed = custom.clone();
        changed.insert("Project".into(), PropValue::Text("Renamed".into()));
        let written = write(&changed, Some(PART)).unwrap();
        assert_eq!(read(&written), changed, "changed: a part that says the new properties");
        assert_eq!(write(&BTreeMap::new(), None), None);
    }
}
