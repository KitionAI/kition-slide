//! What the parts of a presentation are made of, for [`kition_office_core::merge`]: a slide that
//! changed keeps what nobody changed in it. The orders are those of the schema (ECMA-376 part 1).

use std::sync::LazyLock;

use kition_office_core::merge::Grammar;

/// The parts of PresentationML that are merged, by the last word of their content type.
const PARTS: &[&str] = &["main+xml", "slide+xml", "slideLayout+xml", "slideMaster+xml", "notesSlide+xml", "notesMaster+xml", "handoutMaster+xml"];

/// The grammar of a part of the content type `content_type`; `None` where it is taken as a whole.
pub(crate) fn of(content_type: &str) -> Option<&'static Grammar> {
    let ours = content_type.contains("presentationml") || content_type.starts_with("application/vnd.ms-powerpoint");
    let known = content_type.rsplit('.').next().is_some_and(|kind| PARTS.contains(&kind));
    (ours && known).then_some(&*GRAMMAR)
}

static GRAMMAR: LazyLock<Grammar> = LazyLock::new(|| {
    Grammar::drawing()
        .lists("p:spTree p:grpSp p:txBody p:sldIdLst")
        .props("p:sld p:sldLayout p:sldMaster p:notes p:notesMaster p:handoutMaster p:cSld p:bg p:sp p:pic p:graphicFrame p:cxnSp")
        .props("p:nvSpPr p:nvPicPr p:nvGraphicFramePr p:nvCxnSpPr p:nvGrpSpPr p:cNvPr p:nvPr p:cNvSpPr p:cNvPicPr p:spPr p:grpSpPr p:blipFill")
        .props("p:presentation p:txStyles p:titleStyle p:bodyStyle p:otherStyle")
        .objects("p:pic")
        .ends("p:sp p:cxnSp p:graphicFrame")
        .objects("a:graphic")
        .silent("p:nvSpPr p:nvGrpSpPr p:nvCxnSpPr p:nvGraphicFramePr p:spPr p:grpSpPr p:style p:extLst")
        .single("p:nvGrpSpPr p:grpSpPr p:nvSpPr p:spPr p:style p:txBody p:cSld p:spTree")
        .last("p:extLst")
        .identity("p:sp p:pic p:graphicFrame p:cxnSp p:grpSp", "p:cNvPr", "id")
        .identity("p:sldId", "", "id")
        .keys("p:ext", "uri")
        .choice("p:bgPr p:bgRef")
        .choice("a:audioCd a:wavAudioFile a:audioFile a:videoFile a:quickTimeFile")
        .order("p:sld p:sldLayout p:sldMaster p:notes", "p:cSld p:clrMap p:clrMapOvr p:sldLayoutIdLst mc:AlternateContent p:transition p:timing p:hf p:txStyles p:extLst")
        .order("p:cSld", "p:bg p:spTree p:custDataLst p:controls p:extLst")
        .order("p:sp", "p:nvSpPr p:spPr p:style p:txBody p:extLst")
        .order("p:pic", "p:nvPicPr p:blipFill p:spPr p:style p:extLst")
        .order("p:spPr p:grpSpPr", "a:xfrm a:custGeom a:prstGeom a:noFill a:solidFill a:gradFill a:blipFill a:pattFill a:grpFill a:ln a:effectLst a:effectDag a:scene3d a:sp3d a:extLst")
});
