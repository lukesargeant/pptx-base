//! Editor commands: text editing in shapes and cells, shapes, slides, notes.

mod common;
use common::*;
use pptx_base_engine::json::Json;
use pptx_base_engine::pres::Pres;

fn rich() -> (Vec<u8>, Pres) {
    let src = fixture("rich.pptx");
    let p = Pres::open(&src).unwrap();
    (src, p)
}

#[test]
fn typing_enter_and_backspace_in_a_shape() {
    let (_, mut p) = rich();
    let s = p.slides[1].id.clone();
    let r = cmd(&mut p, &format!(r#"{{"cmd":"insert","s":"{s}","i":1,"from":{{"p":0,"o":8}},"to":{{"p":0,"o":8}},"text":"\n"}}"#));
    assert_eq!(r.get("sel").unwrap().get("caret").unwrap().get("p").and_then(Json::num), Some(1.0));
    assert!(shape_text(&shapes(&p, 1)[1]).starts_with("Lantern \nmaking"));
    cmd(&mut p, &format!(r#"{{"cmd":"delete","s":"{s}","i":1,"from":{{"p":0,"o":8}},"to":{{"p":1,"o":0}}}}"#));
    assert!(shape_text(&shapes(&p, 1)[1]).starts_with("Lantern making"));
    // Typing over a selection that spans paragraphs.
    cmd(&mut p, &format!(r#"{{"cmd":"insert","s":"{s}","i":1,"from":{{"p":0,"o":7}},"to":{{"p":2,"o":5}},"text":"!"}}"#));
    assert!(shape_text(&shapes(&p, 1)[1]).starts_with("Lantern! market on the quay"));
}

#[test]
fn formatting_a_range_and_whole_shapes() {
    let (src, mut p) = rich();
    let s = p.slides[2].id.clone();
    cmd(&mut p, &format!(r#"{{"cmd":"format","s":"{s}","i":2,"from":{{"p":0,"o":0}},"to":{{"p":0,"o":7}},"set":{{"b":true,"sz":3200,"font":"Georgia"}}}}"#));
    let r = &shapes(&p, 2)[2].get("text").unwrap().a("paras").unwrap()[0].a("runs").unwrap()[0].clone();
    assert_eq!((r.s("t").unwrap(), r.get("sz").and_then(Json::num), r.s("font").unwrap()), ("Tickets", Some(32.0), "Georgia"));
    cmd(&mut p, &format!(r#"{{"cmd":"para","s":"{s}","i":[2],"set":{{"algn":"r"}}}}"#));
    assert_eq!(shapes(&p, 2)[2].get("text").unwrap().a("paras").unwrap()[0].s("algn").unwrap(), "r");
    // A table formatted as a whole formats every cell.
    cmd(&mut p, &format!(r#"{{"cmd":"format","s":"{s}","i":[5],"set":{{"color":"00AA00"}}}}"#));
    let out = p.export(&src).unwrap();
    assert_eq!(part(&out, "ppt/slides/slide3.xml").matches(r#"<a:srgbClr val="00AA00"/>"#).count(), 9 * 2);
}

#[test]
fn table_cells_take_text() {
    let (_, mut p) = rich();
    let s = p.slides[2].id.clone();
    cmd(&mut p, &format!(r#"{{"cmd":"insert","s":"{s}","i":5,"cell":[1,2],"from":{{"p":0,"o":3}},"to":{{"p":0,"o":3}},"text":"0"}}"#));
    let tbl = shapes(&p, 2)[5].get("tbl").unwrap().clone();
    let cell = &tbl.a("rows").unwrap()[1].a("cells").unwrap()[2];
    assert_eq!(shape_text(cell), "1200");
    let txt = p.text_of(&s, 5, Some((1, 2)), (0, 0), (0, 4)).unwrap();
    assert_eq!(txt, "1200");
}

#[test]
fn shapes_move_resize_style_reorder_duplicate_and_delete() {
    let (src, mut p) = rich();
    let s = p.slides[2].id.clone();
    cmd(&mut p, &format!(r#"{{"cmd":"xfrm","s":"{s}","items":[{{"i":0,"x":100,"y":200,"w":3000,"h":4000}},{{"i":3,"x":0,"y":0,"w":5486400,"h":1828800}}]}}"#));
    let sh = shapes(&p, 2);
    assert_eq!(sh[0].get("x").and_then(Json::num), Some(100.0));
    // Resizing a group scales its children.
    assert_eq!(sh[3].a("kids").unwrap()[1].get("w").and_then(Json::num), Some(1_828_800.0));
    cmd(&mut p, &format!(r#"{{"cmd":"style","s":"{s}","i":[0,1],"fill":"123456","line":"none"}}"#));
    assert_eq!(shapes(&p, 2)[1].get("fill").unwrap().s("c").unwrap(), "123456");
    assert_eq!(shapes(&p, 2)[1].get("line"), Some(&Json::Null));
    let r = cmd(&mut p, &format!(r#"{{"cmd":"order","s":"{s}","i":0,"to":"front"}}"#));
    assert_eq!(r.get("sel").unwrap().a("i").unwrap()[0].num(), Some(5.0));
    assert_eq!(shapes(&p, 2)[5].s("name").unwrap(), "Rounded Rectangle 1");
    let r = cmd(&mut p, &format!(r#"{{"cmd":"dup_shapes","s":"{s}","i":[5]}}"#));
    assert_eq!(r.get("sel").unwrap().a("i").unwrap()[0].num(), Some(6.0));
    let n = shapes(&p, 2).len();
    cmd(&mut p, &format!(r#"{{"cmd":"del_shapes","s":"{s}","i":[6,0]}}"#));
    assert_eq!(shapes(&p, 2).len(), n - 2);
    let q = Pres::open(&p.export(&src).unwrap()).unwrap();
    assert_eq!(shapes(&q, 2).len(), n - 2);
}

#[test]
fn inserted_shapes_text_boxes_and_lines() {
    let (src, mut p) = rich();
    let s = p.slides[0].id.clone();
    for kind in ["text", "roundRect", "line"] {
        cmd(&mut p, &format!(r#"{{"cmd":"add_shape","s":"{s}","kind":"{kind}","x":914400,"y":914400,"w":1828800,"h":914400}}"#));
    }
    let i = shapes(&p, 0).len() - 3;
    cmd(&mut p, &format!(r#"{{"cmd":"insert","s":"{s}","i":{i},"from":{{"p":0,"o":0}},"to":{{"p":0,"o":0}},"text":"Hello"}}"#));
    let sh = shapes(&p, 0);
    assert_eq!(shape_text(&sh[i]), "Hello");
    assert_eq!(sh[i + 1].get("fill").unwrap().s("c").unwrap(), "156082");
    assert_eq!(sh[i + 2].s("kind").unwrap(), "cxn");
    assert!(p.command(&Json::parse(&format!(r#"{{"cmd":"add_shape","s":"{s}","kind":"evil","x":0,"y":0,"w":1,"h":1}}"#)).unwrap()).is_err());
    let out = p.export(&src).unwrap();
    let x = part(&out, "ppt/slides/slide1.xml");
    assert!(x.contains(r#"<p:cNvPr id="4" name="TextBox 3"/><p:cNvSpPr txBox="1"/>"#));
}

#[test]
fn slides_are_added_from_layouts_moved_and_kept() {
    let (_, mut p) = rich();
    let layout = p.layouts.iter().find(|l| l.name == "Title Slide").unwrap().x.path.clone();
    let r = cmd(&mut p, &format!(r#"{{"cmd":"add_slide","at":1,"layout":"{layout}"}}"#));
    let id = r.get("sel").unwrap().s("s").unwrap().to_string();
    assert_eq!(p.slides[1].id, id);
    let sh = shapes(&p, 1);
    assert_eq!(sh.iter().map(|s| s.s("ph").unwrap()).collect::<Vec<_>>(), ["ctrTitle", "subTitle"]);
    cmd(&mut p, &format!(r#"{{"cmd":"move_slide","s":"{id}","to":4}}"#));
    assert_eq!(p.slides[4].id, id);
    while p.slides.len() > 1 {
        let s = p.slides[0].id.clone();
        cmd(&mut p, &format!(r#"{{"cmd":"del_slide","s":"{s}"}}"#));
    }
    let s = p.slides[0].id.clone();
    assert!(p.command(&Json::parse(&format!(r#"{{"cmd":"del_slide","s":"{s}"}}"#)).unwrap()).is_err());
}

#[test]
fn notes_keep_unchanged_paragraphs() {
    let (src, mut p) = rich();
    let s = p.slides[0].id.clone();
    cmd(&mut p, &format!(r#"{{"cmd":"notes","s":"{s}","text":"Welcome everyone. Lanterns go up at dusk.\nSecond thought"}}"#));
    let out = p.export(&src).unwrap();
    let before = part(&src, "ppt/notesSlides/notesSlide1.xml");
    let after = part(&out, "ppt/notesSlides/notesSlide1.xml");
    let first = &before[before.find("<a:p>").unwrap()..before.find("</a:p>").unwrap() + 6];
    assert!(after.contains(first));
    assert!(after.contains("<a:t>Second thought</a:t>"));
}
