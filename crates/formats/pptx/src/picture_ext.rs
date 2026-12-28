//! What Kition holds of a picture and a `.pptx` has no place for, in the extension list of the
//! picture's blip under Kition's own URI, which other programs skip: its saturation, and what its
//! image is called where the image's part has another name. A file without it reads as before.

use crate::xml::{El, Node};

const URI: &str = "https://kition.ai/ns/slide/picture/1";

/// What a media item is called, and the size of the bytes it was called so with: a part another
/// program put other bytes in keeps the name it has.
pub(crate) type Called<'a> = (&'a str, usize);

/// Whether `name` is one a media item can have been given.
pub(crate) fn is_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 255 && !name.chars().any(char::is_control)
}

/// The extension of a picture; `None` when there is nothing to say.
fn element(saturation: Option<f64>, called: Option<Called>) -> Option<El> {
    let mut attrs = Vec::new();
    if let Some(saturation) = saturation.filter(|value| value.is_finite()) {
        attrs.push(("saturation".to_string(), saturation.clamp(0.0, 4.0).to_string()));
    }
    if let Some((name, bytes)) = called {
        attrs.push(("name".to_string(), name.to_string()));
        attrs.push(("bytes".to_string(), bytes.to_string()));
    }
    if attrs.is_empty() {
        return None;
    }
    attrs.insert(0, ("xmlns:k".to_string(), URI.to_string()));
    let picture = El { name: "k:picture".into(), attrs, children: vec![] };
    Some(El { name: "a:ext".into(), attrs: vec![("uri".into(), URI.into())], children: vec![Node::El(picture)] })
}

/// The extension list of a blip: `kept`, the one another program's file gave it, with Kition's own
/// extension after it.
pub(crate) fn list(kept: Option<El>, saturation: Option<f64>, called: Option<Called>) -> Option<El> {
    let Some(own) = element(saturation, called) else { return kept };
    let mut list = kept.unwrap_or_else(|| El { name: "a:extLst".into(), ..Default::default() });
    list.children.push(Node::El(own));
    Some(list)
}

/// An extension list as another program's file gave it: without Kition's own extension, `None` when
/// that was all of it.
pub(crate) fn kept(list: &El) -> Option<El> {
    let own = |node: &Node| matches!(node, Node::El(ext) if ext.attr("uri") == Some(URI));
    if !list.children.iter().any(own) {
        return Some(list.clone());
    }
    let mut list = list.clone();
    list.children.retain(|node| !own(node));
    let empty = list.elements().next().is_none();
    (!empty).then_some(list)
}

fn read(blip: &El) -> Option<&El> {
    blip.child("extLst")?.children_named("ext").find(|ext| ext.attr("uri") == Some(URI))?.child("picture")
}

/// The saturation a blip's own extension gives its picture.
pub(crate) fn saturation(blip: &El) -> Option<f64> {
    read(blip)?.f64("saturation").filter(|value| value.is_finite()).map(|value| value.clamp(0.0, 4.0))
}

/// What a blip's own extension calls its image.
pub(crate) fn called(blip: &El) -> Option<Called<'_>> {
    let own = read(blip)?;
    Some((own.attr("name")?, own.attr("bytes")?.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOREIGN: &str = r#"<a:extLst><a:ext uri="{28A0092B-C50C-407E-A947-70E740481C1C}"><a14:useLocalDpi val="0"/></a:ext></a:extLst>"#;

    fn el(xml: &str) -> El {
        crate::xml::parse(xml.as_bytes()).unwrap().root
    }

    fn blip(list: Option<El>) -> El {
        El { name: "a:blip".into(), attrs: vec![], children: list.into_iter().map(Node::El).collect() }
    }

    #[test]
    fn a_saturation_is_read_back_beside_what_another_program_wrote() {
        for foreign in [None, Some(el(FOREIGN))] {
            assert_eq!(list(foreign.clone(), None, None), foreign, "nothing to say, nothing written");
            let written = list(foreign.clone(), Some(1.5), None);
            assert_eq!(saturation(&blip(written.clone())), Some(1.5));
            assert_eq!(called(&blip(written.clone())), None);
            let written = written.unwrap();
            assert_eq!(kept(&written), foreign);
            assert_eq!(el(&written.to_xml()), written);
        }
        assert_eq!(saturation(&blip(Some(el(FOREIGN)))), None);
        assert_eq!(saturation(&blip(list(None, Some(f64::NAN), None))), None);
        assert_eq!(saturation(&blip(list(None, Some(9.0), None))), Some(4.0), "as far as a picture's goes");
    }
}
