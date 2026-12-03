//! The Kition document id a `.pptx` carries (S7): a custom XML part of Kition's own,
//! `customXml/item<N>.xml` holding `<kition xmlns="urn:kition:slide:1"><docId>…</docId></kition>`,
//! with its properties part (`itemProps<N>.xml`, a fixed `ds:itemID`), related from the
//! presentation by a `customXml` relationship. This is where Office Open XML keeps a program's own
//! data: it is not shown, and other programs keep it when they save. Read, the id is
//! `SlideFile::doc_id` (not a kept part); written, `SlideFile::doc_id` goes there.

use std::io::{Cursor, Write};

use crate::PptxError;
use crate::opc::{self, Package, PackageOut, RelsOut};

/// The namespace of Kition's part.
pub const NAMESPACE: &str = "urn:kition:slide:1";
/// The `customXml` relationship type.
const CUSTOM_XML: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml";
/// The content type of a custom XML properties part.
const CT_ITEM_PROPS: &str = "application/vnd.openxmlformats-officedocument.customXmlProperties+xml";
/// The fixed `ds:itemID` of Kition's part.
const ITEM_ID: &str = "{6B1F2C9E-5D3A-4C47-9E0B-4B6974693053}";
/// Longest id read.
const MAX_ID: usize = 128;

/// The id Kition's part `bytes` holds, when they are Kition's part.
pub(crate) fn read_part(bytes: &[u8]) -> Option<String> {
    let doc = crate::xml::parse(bytes).ok()?;
    let root = &doc.root;
    if root.local() != "kition" || root.attr("xmlns") != Some(NAMESPACE) {
        return None;
    }
    let id = root.child("docId")?.text();
    let id = id.trim();
    (!id.is_empty() && id.len() <= MAX_ID && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then(|| id.to_string())
}

/// Kition's part in `pkg` (a `customXml` relationship of the presentation whose target is
/// Kition's part), and the id it holds.
pub(crate) fn find(pkg: &Package, pres_path: &str) -> Option<(String, String)> {
    pkg.rels(pres_path)
        .items
        .iter()
        .filter(|r| !r.external && r.ty == CUSTOM_XML)
        .find_map(|r| pkg.get(&r.target).and_then(read_part).map(|id| (opc::norm(&r.target), id)))
}

/// Kition's part holding `id`.
fn item_xml(id: &str) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>{}<kition xmlns="{NAMESPACE}"><docId>{}</docId></kition>"#,
        "\n",
        crate::xml::esc(id)
    )
    .into_bytes()
}

/// Kition's part's properties part.
fn props_xml() -> Vec<u8> {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>{}<ds:datastoreItem ds:itemID="{ITEM_ID}" xmlns:ds="http://schemas.openxmlformats.org/officeDocument/2006/customXml"><ds:schemaRefs><ds:schemaRef ds:uri="{NAMESPACE}"/></ds:schemaRefs></ds:datastoreItem>"#,
        "\n"
    )
    .into_bytes()
}

/// Writes Kition's part holding `id` under the first free `customXml/item<N>.xml`, related from the
/// presentation (`presentation`).
pub(crate) fn write(id: &str, pkg: &mut PackageOut, presentation: &mut RelsOut) {
    let Some(n) = (1..10_000).find(|n| !pkg.has_part(&format!("customXml/item{n}.xml")) && !pkg.has_part(&format!("customXml/itemProps{n}.xml")))
    else {
        return;
    };
    let item = format!("customXml/item{n}.xml");
    let props = format!("customXml/itemProps{n}.xml");
    pkg.binary(&item, "application/xml", item_xml(id));
    pkg.xml_part(&props, CT_ITEM_PROPS, props_xml());
    let mut rels = RelsOut::default();
    rels.add("customXmlProps", &format!("itemProps{n}.xml"), false);
    pkg.rels(&item, &rels);
    presentation.add_new(CUSTOM_XML, &opc::relative("ppt/presentation.xml", &item), false);
}

/// The presentation part of `pkg`.
fn presentation_of(pkg: &Package) -> String {
    pkg.rels("").first_of("officeDocument").filter(|r| !r.external).map(|r| r.target.clone()).unwrap_or_else(|| "ppt/presentation.xml".into())
}

/// The Kition document id a `.pptx` carries; `None` when it carries none (a file another program
/// made, or not a package).
pub fn doc_id_of(package: &[u8]) -> Option<String> {
    let pkg = Package::open(package).ok()?;
    find(&pkg, &presentation_of(&pkg)).map(|(_, id)| id)
}

/// `package` (a `.pptx` carrying a Kition document id) carrying `id` instead, every other entry as
/// it was. Errs when the package carries no id (a fork of such a file is the file itself).
pub fn with_doc_id(package: &[u8], id: &str) -> Result<Vec<u8>, PptxError> {
    let pkg = Package::open(package)?;
    let (part, _) = find(&pkg, &presentation_of(&pkg)).ok_or_else(|| PptxError::NotPptx("the package carries no Kition document id".into()))?;
    let zip_err = |e: zip::result::ZipError| PptxError::NotPptx(e.to_string());
    let mut zip = zip::ZipArchive::new(Cursor::new(package)).map_err(zip_err)?;
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..zip.len() {
        let raw = zip.by_index_raw(i).map_err(zip_err)?;
        let name = raw.name().to_string();
        if opc::norm(&name) == part {
            drop(raw);
            let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            out.start_file(name.as_str(), options).map_err(zip_err)?;
            out.write_all(&item_xml(id)).map_err(|e| PptxError::NotPptx(e.to_string()))?;
        } else {
            // Every other entry is copied as it is, compressed bytes and all.
            out.raw_copy_file(raw).map_err(zip_err)?;
        }
    }
    Ok(out.finish().map_err(zip_err)?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_part_round_trips_and_refuses_other_parts() {
        assert_eq!(read_part(&item_xml("0190a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b")).as_deref(), Some("0190a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b"));
        assert_eq!(read_part(br#"<b:Sources xmlns:b="http://schemas.openxmlformats.org/officeDocument/2006/bibliography"/>"#), None);
        assert_eq!(read_part(br#"<kition xmlns="urn:kition:doc:1"><docId>x</docId></kition>"#), None, "another kit's namespace");
        assert_eq!(read_part(br#"<kition xmlns="urn:kition:slide:1"><docId>a b</docId></kition>"#), None, "not an id");
        assert!(crate::xml::parse(&props_xml()).is_ok());
    }
}
