//! The view: inheritance from layout and master, theme colours and fonts,
//! text styles, tables, groups and fallbacks, resolved for the editor.

mod common;
use common::*;
use pptx_base_engine::json::Json;
use pptx_base_engine::pres::Pres;

fn run0(shape: &Json, para: usize) -> Json {
    shape.get("text").unwrap().a("paras").unwrap()[para].a("runs").unwrap()[0].clone()
}

#[test]
fn placeholders_inherit_place_and_style_from_layout_and_master() {
    let p = Pres::open(&fixture("rich.pptx")).unwrap();
    let title = &shapes(&p, 0)[0];
    // The slide's title has no transform; the layout's centred title gives it one.
    assert_eq!(title.get("x").and_then(Json::num), Some(1_524_000.0));
    assert_eq!(title.get("ph").and_then(Json::str), Some("ctrTitle"));
    let r = run0(title, 0);
    // Size from the layout's list style, colour from the master's title style, font from the theme.
    assert_eq!(r.get("sz").and_then(Json::num), Some(60.0));
    assert_eq!(r.s("c").unwrap(), "0E2841");
    assert_eq!(r.s("font").unwrap(), "Georgia");
    assert_eq!(title.get("text").unwrap().s("anchor").unwrap(), "b");
    // Body text: the master's body style, by level, with bullets.
    let body = &shapes(&p, 1)[1];
    let paras = body.get("text").unwrap().a("paras").unwrap();
    assert_eq!(paras[0].get("bu").unwrap().s("t").unwrap(), "•");
    assert_eq!(run0(body, 0).get("sz").and_then(Json::num), Some(28.0));
    assert_eq!(run0(body, 1).get("sz").and_then(Json::num), Some(24.0));
    assert_eq!(paras[1].get("marL").and_then(Json::num), Some(685_800.0));
    assert_eq!(run0(body, 0).s("font").unwrap(), "Verdana");
}

#[test]
fn numbering_counts_and_style_references_colour_shapes() {
    let p = Pres::open(&fixture("rich.pptx")).unwrap();
    let list = &shapes(&p, 1)[2];
    let labels: Vec<String> = list.get("text").unwrap().a("paras").unwrap().iter().map(|p| p.get("bu").unwrap().s("t").unwrap().to_string()).collect();
    assert_eq!(labels, ["1.", "2.", "3."]);
    let oval = &shapes(&p, 2)[1];
    // fillRef accent1, lnRef accent1 shaded, fontRef lt1, line width from the theme's second line style.
    assert_eq!(oval.get("fill").unwrap().s("c").unwrap(), "156082");
    assert_eq!(oval.get("line").unwrap().get("w").and_then(Json::num), Some(19_050.0));
    assert_eq!(run0(oval, 0).s("c").unwrap(), "FFFFFF");
}

#[test]
fn backgrounds_groups_tables_and_masters() {
    let p = Pres::open(&fixture("rich.pptx")).unwrap();
    let v = Json::parse(&p.slide_view(&p.slides[2])).unwrap();
    assert_eq!(v.get("bg").unwrap().s("c").unwrap(), "E8E8E8");
    // The master's accent bar is drawn behind every slide.
    assert_eq!(v.a("behind").unwrap().len(), 1);
    let group = &shapes(&p, 2)[3];
    let kids = group.a("kids").unwrap();
    // Children map from the group's child space (half scale here) to the slide.
    assert_eq!(kids[1].get("x").and_then(Json::num), Some(6_400_800.0 + 3_657_600.0 / 2.0));
    assert_eq!(kids[1].get("w").and_then(Json::num), Some(914_400.0));
    let tbl = shapes(&p, 2)[5].get("tbl").unwrap().clone();
    let rows = tbl.a("rows").unwrap();
    let cell = |r: usize, c: usize| rows[r].a("cells").unwrap()[c].clone();
    assert_eq!(cell(0, 0).get("fill").unwrap().s("c").unwrap(), "156082");
    let head = cell(0, 1).get("text").unwrap().a("paras").unwrap()[0].a("runs").unwrap()[0].clone();
    assert_eq!(head.get("b"), Some(&Json::Bool(true)));
    assert_ne!(cell(1, 0).get("fill"), cell(2, 0).get("fill"), "banded rows");
}

#[test]
fn fallbacks_and_smartart_drawings_show() {
    let p = Pres::open(&fixture("rich.pptx")).unwrap();
    let s = shapes(&p, 3);
    let alt = &s[1];
    assert_eq!(alt.s("kind").unwrap(), "alt");
    let pic = &alt.a("kids").unwrap()[0];
    assert_eq!(pic.s("kind").unwrap(), "pic");
    let src = fixture("rich.pptx");
    assert_eq!(p.image(&src, pic.s("img").unwrap()).unwrap().1, "image/png");
    let diagram = &s[2];
    assert_eq!(diagram.s("what").unwrap(), "diagram");
    let kids = diagram.a("kids").unwrap();
    assert_eq!(kids.len(), 2);
    assert_eq!(shape_text(&kids[1]), "Launch");
    // Drawing coordinates are relative to the frame.
    assert_eq!(kids[1].get("x").and_then(Json::num), Some(838_200.0 + 2_286_000.0));
}

#[test]
fn empty_placeholders_offer_a_prompt() {
    let p = Pres::open(&pptx_base_engine::template::blank()).unwrap();
    let s = shapes(&p, 0);
    assert_eq!(s[0].get("text").unwrap().s("prompt").unwrap(), "Click to add title");
    assert_eq!(s[1].get("text").unwrap().s("prompt").unwrap(), "Click to add subtitle");
    let v = view(&p);
    assert_eq!(v.a("layouts").unwrap().len(), 6);
}

#[test]
fn views_are_incremental_by_slide() {
    let mut p = Pres::open(&fixture("rich.pptx")).unwrap();
    let rev = view(&p).get("rev").and_then(Json::num).unwrap() as u64;
    let s = p.slides[1].id.clone();
    cmd(&mut p, &format!(r#"{{"cmd":"notes","s":"{s}","text":"New"}}"#));
    let v = Json::parse(&p.view(rev)).unwrap();
    let Json::Obj(data) = v.get("data").unwrap() else { panic!() };
    assert_eq!(data.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), vec![s.as_str()]);
    assert_eq!(data[0].1.s("notes").unwrap(), "New");
}

#[test]
fn hostile_values_never_reach_the_editor() {
    let src = fixture("rich.pptx");
    let mut p = Pres::open(&src).unwrap();
    let s = p.slides[2].id.clone();
    let evil = r#"<p:sp><p:nvSpPr><p:cNvPr id="40" name="&lt;img src=x onerror=alert(1)&gt;"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="1e400" y="NaN"/><a:ext cx="10" cy="10"/></a:xfrm><a:prstGeom prst="rect;background:url(x)"><a:avLst><a:gd name="adj" fmla="val 1e999"/></a:avLst></a:prstGeom><a:solidFill><a:srgbClr val="red;x:y"/></a:solidFill><a:ln><a:solidFill><a:srgbClr val="00FF00"/></a:solidFill><a:prstDash val="url(x)"/></a:ln></p:spPr><p:txBody><a:bodyPr anchor="x&quot;"/><a:p><a:r><a:rPr sz="99999999"><a:latin typeface="x;}body{display:none"/></a:rPr><a:t>&lt;b&gt;hi&lt;/b&gt;</a:t></a:r></a:p></p:txBody></p:sp>"#;
    p.apply_all(&[pptx_base_engine::ops::Op::Shapes { s: s.clone(), at: 0, del: 0, ins: vec![evil.to_string()] }]).unwrap();
    let shape = &shapes(&p, 2)[0];
    let text = shape.to_owned();
    assert_eq!(text.get("geom").unwrap().s("prst").unwrap(), "rect");
    assert!(text.get("fill").is_none());
    assert!(text.get("line").unwrap().get("dash").is_none());
    let r = run0(shape, 0);
    assert_eq!(r.s("t").unwrap(), "<b>hi</b>", "text stays text");
    assert!(r.get("font").and_then(Json::str).is_none_or(|f| f != "x;}body{display:none"));
    assert_eq!(shape.get("text").unwrap().s("anchor").unwrap(), "t");
    // Numbers are finite (non-finite ones are null in JSON).
    assert!(matches!(shape.get("x"), Some(Json::Num(_)) | Some(Json::Null)));
}
