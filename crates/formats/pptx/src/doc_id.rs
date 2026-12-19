//! A `.pptx` carries no Kition identity (document-data A1): no document id is written into it.
//! Older builds wrote one in a custom XML part of Kition's own, `customXml/item<N>.xml` holding
//! `<kition xmlns="urn:kition:slide:1"><docId>…</docId></kition>`, related from the presentation.
//! Such a part is found only so that it is not kept: it is not read, and the next save drops it.

use crate::opc::{self, Package};

/// The namespace of the part older builds wrote.
const NAMESPACE: &str = "urn:kition:slide:1";
/// The `customXml` relationship type.
const CUSTOM_XML: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml";

/// Whether `bytes` are Kition's old part.
fn is_part(bytes: &[u8]) -> bool {
    crate::xml::parse(bytes).ok().is_some_and(|doc| doc.root.local() == "kition" && doc.root.attr("xmlns") == Some(NAMESPACE))
}

/// Kition's old part in `pkg` (a `customXml` relationship of the presentation whose target is that
/// part), by its normalized name.
pub(crate) fn find(pkg: &Package, pres_path: &str) -> Option<String> {
    pkg.rels(pres_path)
        .items
        .iter()
        .filter(|r| !r.external && r.ty == CUSTOM_XML)
        .find_map(|r| pkg.get(&r.target).filter(|bytes| is_part(bytes)).map(|_| opc::norm(&r.target)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_files_part_is_recognised_and_other_parts_are_not() {
        assert!(is_part(br#"<kition xmlns="urn:kition:slide:1"><docId>0190a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b</docId></kition>"#));
        assert!(!is_part(br#"<b:Sources xmlns:b="http://schemas.openxmlformats.org/officeDocument/2006/bibliography"/>"#));
        assert!(!is_part(br#"<kition xmlns="urn:kition:doc:1"><docId>x</docId></kition>"#), "another kit's namespace");
    }
}
