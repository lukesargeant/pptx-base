//! The blank presentation the editor starts from, and the pieces new slides
//! and notes are built from. Everything here is written for pptx-base: a
//! plain theme, one master, six common layouts and a 16:9 slide.

use crate::zip::ZipWriter;

const DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n";
pub const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const PKG: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub const THEME: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n",
    r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Base"><a:themeElements>"#,
    r#"<a:clrScheme name="Base"><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1><a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1>"#,
    r#"<a:dk2><a:srgbClr val="1F2A44"/></a:dk2><a:lt2><a:srgbClr val="E8EBF0"/></a:lt2><a:accent1><a:srgbClr val="2F6FDE"/></a:accent1><a:accent2><a:srgbClr val="E0703A"/></a:accent2>"#,
    r#"<a:accent3><a:srgbClr val="3BA676"/></a:accent3><a:accent4><a:srgbClr val="8C5BD6"/></a:accent4><a:accent5><a:srgbClr val="D6A419"/></a:accent5><a:accent6><a:srgbClr val="2BA3B8"/></a:accent6>"#,
    r#"<a:hlink><a:srgbClr val="2F6FDE"/></a:hlink><a:folHlink><a:srgbClr val="8C5BD6"/></a:folHlink></a:clrScheme>"#,
    r#"<a:fontScheme name="Base"><a:majorFont><a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme>"#,
    r#"<a:fmtScheme name="Base"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"><a:tint val="60000"/></a:schemeClr></a:solidFill><a:solidFill><a:schemeClr val="phClr"><a:shade val="80000"/></a:schemeClr></a:solidFill></a:fillStyleLst>"#,
    r#"<a:lnStyleLst><a:ln w="12700" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln><a:ln w="19050" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln><a:ln w="25400" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln></a:lnStyleLst>"#,
    r#"<a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>"#,
    r#"<a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"><a:tint val="95000"/></a:schemeClr></a:solidFill><a:solidFill><a:schemeClr val="phClr"><a:shade val="90000"/></a:schemeClr></a:solidFill></a:bgFillStyleLst></a:fmtScheme>"#,
    r#"</a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>"#
);

const GRP: &str = r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#;

/// A placeholder shape for a master or layout.
fn ph(id: u32, name: &str, ph: &str, xfrm: Option<(i64, i64, i64, i64)>, body_pr: &str, lst: &str, prompt: &str) -> String {
    let xf = xfrm.map(|(x, y, cx, cy)| format!(r#"<a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>"#)).unwrap_or_default();
    let text = if prompt.is_empty() { r#"<a:p><a:endParaRPr lang="en-US"/></a:p>"#.to_string() } else { format!(r#"<a:p><a:r><a:rPr lang="en-US"/><a:t>{prompt}</a:t></a:r><a:endParaRPr lang="en-US"/></a:p>"#) };
    format!(r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph {ph}/></p:nvPr></p:nvSpPr><p:spPr>{xf}</p:spPr><p:txBody>{body_pr}<a:lstStyle>{lst}</a:lstStyle>{text}</p:txBody></p:sp>"#)
}

const W: i64 = 12_192_000;
const H: i64 = 6_858_000;

fn footers(first: u32) -> String {
    let small = r#"<a:lvl1pPr><a:defRPr sz="1200"><a:solidFill><a:schemeClr val="tx1"><a:tint val="75000"/></a:schemeClr></a:solidFill></a:defRPr></a:lvl1pPr>"#;
    [
        ph(first, "Date Placeholder", r#"type="dt" sz="half" idx="10""#, Some((838_200, 6_356_350, 2_743_200, 365_125)), r#"<a:bodyPr anchor="ctr"/>"#, small, ""),
        ph(first + 1, "Footer Placeholder", r#"type="ftr" sz="quarter" idx="11""#, Some((4_038_600, 6_356_350, 4_114_800, 365_125)), r#"<a:bodyPr anchor="ctr"/>"#, &small.replace("<a:lvl1pPr>", r#"<a:lvl1pPr algn="ctr">"#), ""),
        ph(first + 2, "Slide Number Placeholder", r#"type="sldNum" sz="quarter" idx="12""#, Some((8_610_600, 6_356_350, 2_743_200, 365_125)), r#"<a:bodyPr anchor="ctr"/>"#, &small.replace("<a:lvl1pPr>", r#"<a:lvl1pPr algn="r">"#), ""),
    ]
    .concat()
}

fn master() -> String {
    let lvl = |n: u32, sz: u32, mar: i64| {
        format!(
            r#"<a:lvl{n}pPr marL="{mar}" indent="-228600" algn="l" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:lnSpc><a:spcPct val="90000"/></a:lnSpc><a:spcBef><a:spcPts val="1000"/></a:spcBef><a:buFont typeface="Arial"/><a:buChar char="•"/><a:defRPr sz="{sz}" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl{n}pPr>"#
        )
    };
    let body: String = [(1, 2800, 228_600), (2, 2400, 685_800), (3, 2000, 1_143_000), (4, 1800, 1_600_200), (5, 1800, 2_057_400)].iter().map(|&(n, s, m)| lvl(n, s, m)).collect();
    let other: String = (1..=5).map(|n| format!(r#"<a:lvl{n}pPr marL="{}" algn="l" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:defRPr sz="1800" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl{n}pPr>"#, (n - 1) * 457_200)).collect();
    format!(
        r#"{DECL}<p:sldMaster {NS}><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg><p:spTree>{GRP}{}{}{}</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst>{}</p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:lnSpc><a:spcPct val="90000"/></a:lnSpc><a:spcBef><a:spcPct val="0"/></a:spcBef><a:buNone/><a:defRPr sz="4400" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mj-lt"/><a:ea typeface="+mj-ea"/><a:cs typeface="+mj-cs"/></a:defRPr></a:lvl1pPr></p:titleStyle><p:bodyStyle>{body}</p:bodyStyle><p:otherStyle><a:defPPr><a:defRPr lang="en-US"/></a:defPPr>{other}</p:otherStyle></p:txStyles></p:sldMaster>"#,
        ph(2, "Title Placeholder 1", r#"type="title""#, Some((838_200, 365_125, 10_515_600, 1_325_563)), r#"<a:bodyPr vert="horz" lIns="91440" tIns="45720" rIns="91440" bIns="45720" rtlCol="0" anchor="ctr"><a:normAutofit/></a:bodyPr>"#, "", "Click to edit the title style"),
        ph(3, "Text Placeholder 2", r#"type="body" idx="1""#, Some((838_200, 1_825_625, 10_515_600, 4_351_338)), r#"<a:bodyPr vert="horz" lIns="91440" tIns="45720" rIns="91440" bIns="45720" rtlCol="0"><a:normAutofit/></a:bodyPr>"#, "", "Click to edit the text styles"),
        footers(4),
        (1..=LAYOUTS.len()).map(|i| format!(r#"<p:sldLayoutId id="{}" r:id="rId{i}"/>"#, 2_147_483_648u64 + i as u64)).collect::<String>(),
    )
}

/// The layouts: name, type, and their placeholders' XML.
const LAYOUTS: &[(&str, &str)] = &[("Title Slide", "title"), ("Title and Content", "obj"), ("Section Header", "secHead"), ("Two Content", "twoObj"), ("Title Only", "titleOnly"), ("Blank", "blank")];

fn layout(i: usize) -> String {
    let (name, kind) = LAYOUTS[i];
    let shapes = match kind {
        "title" => [
            ph(2, "Title 1", r#"type="ctrTitle""#, Some((1_524_000, 1_122_363, 9_144_000, 2_387_600)), r#"<a:bodyPr anchor="b"/>"#, r#"<a:lvl1pPr algn="ctr"><a:defRPr sz="6000"/></a:lvl1pPr>"#, "Click to edit the title style"),
            ph(3, "Subtitle 2", r#"type="subTitle" idx="1""#, Some((1_524_000, 3_602_038, 9_144_000, 1_655_762)), "<a:bodyPr/>", r#"<a:lvl1pPr marL="0" indent="0" algn="ctr"><a:buNone/><a:defRPr sz="2400"/></a:lvl1pPr>"#, "Click to edit the subtitle style"),
        ]
        .concat(),
        "obj" => [ph(2, "Title 1", r#"type="title""#, None, "<a:bodyPr/>", "", "Click to edit the title style"), ph(3, "Content Placeholder 2", r#"idx="1""#, None, "<a:bodyPr/>", "", "Click to edit the text styles")].concat(),
        "secHead" => [
            ph(2, "Title 1", r#"type="title""#, Some((831_850, 1_709_738, 10_515_600, 2_852_737)), r#"<a:bodyPr anchor="b"/>"#, r#"<a:lvl1pPr><a:defRPr sz="6000"/></a:lvl1pPr>"#, "Click to edit the title style"),
            ph(3, "Text Placeholder 2", r#"type="body" idx="1""#, Some((831_850, 4_589_463, 10_515_600, 1_500_187)), "<a:bodyPr/>", r#"<a:lvl1pPr marL="0" indent="0"><a:buNone/><a:defRPr sz="2400"><a:solidFill><a:schemeClr val="tx1"><a:tint val="75000"/></a:schemeClr></a:solidFill></a:defRPr></a:lvl1pPr>"#, "Click to edit the text styles"),
        ]
        .concat(),
        "twoObj" => [
            ph(2, "Title 1", r#"type="title""#, None, "<a:bodyPr/>", "", "Click to edit the title style"),
            ph(3, "Content Placeholder 2", r#"sz="half" idx="1""#, Some((838_200, 1_825_625, 5_181_600, 4_351_338)), "<a:bodyPr/>", "", "Click to edit the text styles"),
            ph(4, "Content Placeholder 3", r#"sz="half" idx="2""#, Some((6_172_200, 1_825_625, 5_181_600, 4_351_338)), "<a:bodyPr/>", "", "Click to edit the text styles"),
        ]
        .concat(),
        "titleOnly" => ph(2, "Title 1", r#"type="title""#, None, "<a:bodyPr/>", "", "Click to edit the title style"),
        _ => String::new(),
    };
    let foot = footers(10);
    format!(r#"{DECL}<p:sldLayout {NS} type="{kind}" preserve="1"><p:cSld name="{name}"><p:spTree>{GRP}{shapes}{foot}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#)
}

/// A slide's XML around its shapes.
pub fn slide_xml(shapes: &str) -> String {
    format!(r#"{DECL}<p:sld {NS}><p:cSld><p:spTree>{GRP}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#)
}

pub const NOTES_MASTER: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n",
    r#"<p:notesMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg><p:spTree>"#,
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide Image Placeholder 1"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg" idx="2"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="685800" y="1143000"/><a:ext cx="5486400" cy="3086100"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln w="12700"><a:solidFill><a:prstClr val="black"/></a:solidFill></a:ln></p:spPr></p:sp>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Notes Placeholder 2"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="body" sz="quarter" idx="3"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="685800" y="4400550"/><a:ext cx="5486400" cy="3600450"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr vert="horz" lIns="91440" tIns="45720" rIns="91440" bIns="45720" rtlCol="0"/><a:lstStyle/><a:p><a:pPr lvl="0"/><a:r><a:rPr lang="en-US"/><a:t>Click to edit the notes styles</a:t></a:r></a:p></p:txBody></p:sp>"#,
    r#"</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>"#,
    r#"<p:notesStyle><a:lvl1pPr marL="0" algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:defRPr sz="1200" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl1pPr></p:notesStyle></p:notesMaster>"#
);

/// The body placeholder of a notes slide.
pub fn notes_body_sp(p: &str, a: &str) -> String {
    format!(r#"<{p}:sp><{p}:nvSpPr><{p}:cNvPr id="3" name="Notes Placeholder 2"/><{p}:cNvSpPr><{a}:spLocks noGrp="1"/></{p}:cNvSpPr><{p}:nvPr><{p}:ph type="body" idx="1"/></{p}:nvPr></{p}:nvSpPr><{p}:spPr/><{p}:txBody><{a}:bodyPr/><{a}:lstStyle/><{a}:p><{a}:endParaRPr lang="en-US" dirty="0"/></{a}:p></{p}:txBody></{p}:sp>"#)
}

/// A notes slide with an empty body; `pres::set_notes` fills it.
pub const NOTES: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n",
    r#"<p:notes xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree>"#,
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide Image Placeholder 1"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Notes Placeholder 2"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US" dirty="0"/></a:p></p:txBody></p:sp>"#,
    r#"</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>"#
);

fn rels(items: &[(&str, &str)]) -> String {
    let body: String = items
        .iter()
        .enumerate()
        .map(|(i, (kind, target))| {
            let kind = if kind.starts_with("http") { kind.to_string() } else { format!("{R}/{kind}") };
            format!(r#"<Relationship Id="rId{}" Type="{kind}" Target="{target}"/>"#, i + 1)
        })
        .collect();
    format!(r#"{DECL}<Relationships xmlns="{PKG}">{body}</Relationships>"#)
}

/// A new, blank presentation: one title slide.
pub fn blank() -> Vec<u8> {
    let n = LAYOUTS.len();
    let mut types = String::from(r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>"#);
    let ov = |types: &mut String, part: &str, kind: &str| types.push_str(&format!(r#"<Override PartName="/{part}" ContentType="application/vnd.openxmlformats-officedocument.{kind}"/>"#));
    ov(&mut types, "ppt/presentation.xml", "presentationml.presentation.main+xml");
    ov(&mut types, "ppt/slideMasters/slideMaster1.xml", "presentationml.slideMaster+xml");
    for i in 1..=n {
        ov(&mut types, &format!("ppt/slideLayouts/slideLayout{i}.xml"), "presentationml.slideLayout+xml");
    }
    ov(&mut types, "ppt/slides/slide1.xml", "presentationml.slide+xml");
    ov(&mut types, "ppt/notesMasters/notesMaster1.xml", "presentationml.notesMaster+xml");
    ov(&mut types, "ppt/theme/theme1.xml", "theme+xml");
    ov(&mut types, "ppt/theme/theme2.xml", "theme+xml");
    ov(&mut types, "ppt/presProps.xml", "presentationml.presProps+xml");
    ov(&mut types, "ppt/viewProps.xml", "presentationml.viewProps+xml");
    ov(&mut types, "ppt/tableStyles.xml", "presentationml.tableStyles+xml");
    types.push_str(r#"<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>"#);
    ov(&mut types, "docProps/app.xml", "extended-properties+xml");
    let types = format!(r#"{DECL}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">{types}</Types>"#);

    let mut master_rels: Vec<(String, String)> = (1..=n).map(|i| ("slideLayout".to_string(), format!("../slideLayouts/slideLayout{i}.xml"))).collect();
    master_rels.push(("theme".into(), "../theme/theme1.xml".into()));
    let master_rels: Vec<(&str, &str)> = master_rels.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let title = r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="ctrTitle"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US" dirty="0"/></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Subtitle 2"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="subTitle" idx="1"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US" dirty="0"/></a:p></p:txBody></p:sp>"#;

    let mut z = ZipWriter::new();
    z.add("[Content_Types].xml", types.as_bytes());
    z.add("_rels/.rels", rels(&[("officeDocument", "ppt/presentation.xml"), ("http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties", "docProps/core.xml"), ("extended-properties", "docProps/app.xml")]).as_bytes());
    z.add("docProps/core.xml", format!(r#"{DECL}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>Presentation</dc:title></cp:coreProperties>"#).as_bytes());
    z.add("docProps/app.xml", format!(r#"{DECL}<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>pptx-base</Application><Slides>1</Slides></Properties>"#).as_bytes());
    z.add(
        "ppt/presentation.xml",
        format!(r#"{DECL}<p:presentation {NS} saveSubsetFonts="1"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:notesMasterIdLst><p:notesMasterId r:id="rId3"/></p:notesMasterIdLst><p:sldIdLst><p:sldId id="256" r:id="rId2"/></p:sldIdLst><p:sldSz cx="{W}" cy="{H}"/><p:notesSz cx="6858000" cy="9144000"/><p:defaultTextStyle><a:defPPr><a:defRPr lang="en-US"/></a:defPPr><a:lvl1pPr marL="0" algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:defRPr sz="1800" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl1pPr></p:defaultTextStyle></p:presentation>"#).as_bytes(),
    );
    z.add("ppt/_rels/presentation.xml.rels", rels(&[("slideMaster", "slideMasters/slideMaster1.xml"), ("slide", "slides/slide1.xml"), ("notesMaster", "notesMasters/notesMaster1.xml"), ("theme", "theme/theme1.xml"), ("presProps", "presProps.xml"), ("viewProps", "viewProps.xml"), ("tableStyles", "tableStyles.xml")]).as_bytes());
    z.add("ppt/slideMasters/slideMaster1.xml", master().as_bytes());
    z.add("ppt/slideMasters/_rels/slideMaster1.xml.rels", rels(&master_rels).as_bytes());
    for i in 0..n {
        z.add(&format!("ppt/slideLayouts/slideLayout{}.xml", i + 1), layout(i).as_bytes());
        z.add(&format!("ppt/slideLayouts/_rels/slideLayout{}.xml.rels", i + 1), rels(&[("slideMaster", "../slideMasters/slideMaster1.xml")]).as_bytes());
    }
    z.add("ppt/slides/slide1.xml", slide_xml(title).as_bytes());
    z.add("ppt/slides/_rels/slide1.xml.rels", rels(&[("slideLayout", "../slideLayouts/slideLayout1.xml")]).as_bytes());
    z.add("ppt/notesMasters/notesMaster1.xml", NOTES_MASTER.as_bytes());
    z.add("ppt/notesMasters/_rels/notesMaster1.xml.rels", rels(&[("theme", "../theme/theme2.xml")]).as_bytes());
    z.add("ppt/theme/theme1.xml", THEME.as_bytes());
    z.add("ppt/theme/theme2.xml", THEME.as_bytes());
    z.add("ppt/presProps.xml", format!(r#"{DECL}<p:presentationPr {NS}/>"#).as_bytes());
    z.add("ppt/viewProps.xml", format!(r#"{DECL}<p:viewPr {NS}><p:normalViewPr><p:restoredLeft sz="15620"/><p:restoredTop sz="94660"/></p:normalViewPr><p:gridSpacing cx="76200" cy="76200"/></p:viewPr>"#).as_bytes());
    z.add("ppt/tableStyles.xml", format!(r#"{DECL}<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}"/>"#).as_bytes());
    z.finish()
}
