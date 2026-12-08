//! Fidelity: unedited files come back byte for byte, and edits rewrite only
//! the parts they touch.

mod common;
use common::*;
use pptx_base_engine::json::Json;
use pptx_base_engine::pres::Pres;
use pptx_base_engine::template::blank;

#[test]
fn exporting_an_unedited_file_returns_it_unchanged() {
    for name in FIXTURES {
        let src = fixture(name);
        let p = Pres::open(&src).unwrap();
        // Looking at it changes nothing either.
        p.view(0);
        assert_eq!(p.export(&src).unwrap(), src, "{name}");
    }
    let b = blank();
    assert_eq!(Pres::open(&b).unwrap().export(&b).unwrap(), b);
}

#[test]
fn editing_then_undoing_returns_the_file_unchanged() {
    for name in FIXTURES {
        let src = fixture(name);
        let mut p = Pres::open(&src).unwrap();
        let s0 = p.slides[0].id.clone();
        let s2 = p.slides[2].id.clone();
        let mut undo = Vec::new();
        for c in [
            format!(r#"{{"cmd":"insert","s":"{s0}","i":0,"from":{{"p":0,"o":7}},"to":{{"p":0,"o":7}},"text":"Big "}}"#),
            format!(r#"{{"cmd":"format","s":"{s0}","i":[0,1],"set":{{"b":true,"color":"FF0000"}}}}"#),
            format!(r#"{{"cmd":"xfrm","s":"{s2}","items":[{{"i":0,"x":1,"y":2,"w":300,"h":400}}]}}"#),
            format!(r#"{{"cmd":"add_shape","s":"{s2}","kind":"star5","x":0,"y":0,"w":914400,"h":914400}}"#),
            format!(r#"{{"cmd":"del_shapes","s":"{s2}","i":[1,3]}}"#),
            format!(r#"{{"cmd":"notes","s":"{s0}","text":"Changed notes\nTwo lines"}}"#),
            format!(r#"{{"cmd":"notes","s":"{s2}","text":"Notes for a slide that had none"}}"#),
            format!(r#"{{"cmd":"dup_slide","s":"{s0}"}}"#),
            format!(r#"{{"cmd":"move_slide","s":"{s2}","to":0}}"#),
            format!(r#"{{"cmd":"del_slide","s":"{s0}"}}"#),
            r#"{"cmd":"size","cx":9144000,"cy":6858000}"#.to_string(),
            r#"{"cmd":"add_slide","at":1}"#.to_string(),
        ] {
            let done = p.command(&Json::parse(&c).unwrap()).unwrap_or_else(|e| panic!("{c}: {e}"));
            undo.push(done.undo);
        }
        assert_ne!(p.export(&src).unwrap(), src);
        for u in undo.iter().rev() {
            p.apply_all(u).unwrap();
        }
        assert_eq!(p.export(&src).unwrap(), src, "{name}");
    }
}

#[test]
fn typing_rewrites_only_that_slide() {
    let src = fixture("rich.pptx");
    let mut p = Pres::open(&src).unwrap();
    let s = p.slides[1].id.clone();
    cmd(&mut p, &format!(r#"{{"cmd":"insert","s":"{s}","i":1,"from":{{"p":2,"o":0}},"to":{{"p":2,"o":0}},"text":"Busy "}}"#));
    let out = p.export(&src).unwrap();
    assert_eq!(changed_parts(&src, &out), vec!["ppt/slides/slide2.xml"]);
    let before = part(&src, "ppt/slides/slide2.xml");
    let after = part(&out, "ppt/slides/slide2.xml");
    // Only that paragraph changed: the text around it is the same.
    let at = before.find("Night market").unwrap();
    let p_start = before[..at].rfind("<a:p>").unwrap();
    assert_eq!(&before[..p_start], &after[..p_start]);
    let p_end = before[at..].find("</a:p>").unwrap() + at;
    assert!(after.ends_with(&before[p_end..]));
    assert!(after.contains("<a:t>Busy Night market on the quay</a:t>"));
    // Reopening the export shows the edit.
    let q = Pres::open(&out).unwrap();
    assert!(shape_text(&shapes(&q, 1)[1]).contains("Busy Night market"));
}

#[test]
fn new_slides_notes_and_pictures_become_parts() {
    for name in FIXTURES {
        let src = fixture(name);
        let mut p = Pres::open(&src).unwrap();
        let first = p.slides[0].id.clone();
        let res = cmd(&mut p, &format!(r#"{{"cmd":"dup_slide","s":"{first}"}}"#));
        let dup = res.get("sel").unwrap().s("s").unwrap().to_string();
        cmd(&mut p, &format!(r#"{{"cmd":"notes","s":"{dup}","text":"Copied, then changed"}}"#));
        let added = cmd(&mut p, r#"{"cmd":"add_slide","layout":null}"#);
        let new = added.get("sel").unwrap().s("s").unwrap().to_string();
        let png = fixture_png();
        p.media.push(pptx_base_engine::pres::Media { rid: "rIdPptxBaseImg1".into(), ext: "png".into(), bytes: png.clone() });
        cmd(&mut p, &format!(r#"{{"cmd":"add_image","s":"{new}","media":"rIdPptxBaseImg1","x":0,"y":0,"w":914400,"h":914400,"name":"Lantern"}}"#));
        cmd(&mut p, &format!(r#"{{"cmd":"notes","s":"{new}","text":"Brand new notes"}}"#));
        let out = p.export(&src).unwrap();
        let q = Pres::open(&out).unwrap();
        assert_eq!(q.slides.len(), p.slides.len(), "{name}");
        assert_eq!(Pres::notes_text(&q.slides[1].notes), "Copied, then changed");
        assert_eq!(Pres::notes_text(&q.slides.last().unwrap().notes), "Brand new notes");
        // The original's notes are untouched.
        assert_eq!(Pres::notes_text(&q.slides[0].notes), Pres::notes_text(&p.slides[0].notes));
        let v = view(&q);
        let last = q.slides.last().unwrap();
        let shapes = Json::parse(&q.slide_view(last)).unwrap();
        let pic = shapes.get("shapes").unwrap().arr().unwrap().iter().find(|s| s.get("kind").and_then(Json::str) == Some("pic")).cloned().expect("picture");
        let key = pic.s("img").unwrap();
        assert_eq!(q.image(&out, key).unwrap().0, png, "{name}");
        assert!(v.get("slides").is_some());
        // Exporting the export unedited gives it back unchanged.
        assert_eq!(q.export(&out).unwrap(), out);
    }
}

#[test]
fn deleting_slides_drops_their_parts_and_sections() {
    let src = fixture("rich.pptx");
    let mut p = Pres::open(&src).unwrap();
    let first = p.slides[0].id.clone();
    cmd(&mut p, &format!(r#"{{"cmd":"del_slide","s":"{first}"}}"#));
    let out = p.export(&src).unwrap();
    let changed = changed_parts(&src, &out);
    for gone in ["ppt/slides/slide1.xml", "ppt/slides/_rels/slide1.xml.rels", "ppt/notesSlides/notesSlide1.xml"] {
        assert!(changed.contains(&gone.to_string()), "{gone} in {changed:?}");
    }
    let pres = part(&out, "ppt/presentation.xml");
    assert!(!pres.contains(r#"<p:sldId id="256""#));
    assert!(pres.contains(r#"<p14:section name="Opening" id="{A1B2C3D4-0000-4000-8000-000000000001}"><p14:sldIdLst><p14:sldId id="257"/></p14:sldIdLst>"#), "{pres}");
    assert!(!part(&out, "[Content_Types].xml").contains("/ppt/slides/slide1.xml"));
    assert_eq!(Pres::open(&out).unwrap().slides.len(), 3);
}

#[test]
fn new_slides_join_the_section_of_the_slide_before() {
    let src = fixture("rich.pptx");
    let mut p = Pres::open(&src).unwrap();
    let first = p.slides[0].id.clone();
    cmd(&mut p, &format!(r#"{{"cmd":"dup_slide","s":"{first}"}}"#));
    let out = p.export(&src).unwrap();
    let pres = part(&out, "ppt/presentation.xml");
    assert!(pres.contains(r#"<p14:sldIdLst><p14:sldId id="256"/><p14:sldId id="260"/><p14:sldId id="257"/></p14:sldIdLst>"#), "{pres}");
}

#[test]
fn files_without_a_notes_master_get_one_for_new_notes() {
    let src = fixture("rich.pptx");
    // Remove the notes master and every notes slide, as files that never had notes are.
    let z = pptx_base_engine::zip::Zip::open(&src).unwrap();
    let mut w = pptx_base_engine::zip::ZipWriter::new();
    for n in &z.order {
        let mut data = z.read(n).unwrap();
        if n.contains("notes") || n.contains("theme2") {
            continue;
        }
        if n.ends_with(".rels") || n.ends_with("presentation.xml") || n == "[Content_Types].xml" {
            let t = String::from_utf8(data).unwrap();
            let t = regex_lite_remove(&t, "<Relationship ", "notes");
            let t = regex_lite_remove(&t, "<Override ", "notes");
            let t = regex_lite_remove(&t, "<Override ", "theme2");
            let t = t.replace(r#"<p:notesMasterIdLst><p:notesMasterId r:id="rId2"/></p:notesMasterIdLst>"#, "");
            data = t.into_bytes();
        }
        w.add(n, &data);
    }
    let src = w.finish();
    let mut p = Pres::open(&src).unwrap();
    assert!(p.notes_master.is_none());
    let s = p.slides[0].id.clone();
    cmd(&mut p, &format!(r#"{{"cmd":"notes","s":"{s}","text":"Fresh"}}"#));
    let out = p.export(&src).unwrap();
    let q = Pres::open(&out).unwrap();
    assert!(q.notes_master.is_some());
    assert_eq!(Pres::notes_text(&q.slides[0].notes), "Fresh");
    assert!(part(&out, "ppt/presentation.xml").contains("<p:notesMasterIdLst>"));
}

/// Drop every `<tag …/>` element whose text contains `needle`.
fn regex_lite_remove(s: &str, tag: &str, needle: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(tag) {
        let end = rest[i..].find("/>").map(|e| i + e + 2).unwrap_or(rest.len());
        out.push_str(&rest[..i]);
        if !rest[i..end].contains(needle) {
            out.push_str(&rest[i..end]);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn fixture_png() -> Vec<u8> {
    let src = fixture("rich.pptx");
    let z = pptx_base_engine::zip::Zip::open(&src).unwrap();
    z.read("ppt/media/image1.png").unwrap()
}

#[test]
fn parts_with_a_byte_order_mark_take_edits() {
    // The XML reader's positions skip the mark; edits spliced by position must still land.
    let src = with_byte_order_marks(&fixture("rich.pptx"));
    let mut p = Pres::open(&src).unwrap();
    assert_eq!(p.export(&src).unwrap(), src);
    let s = p.slides[0].id.clone();
    cmd(&mut p, &format!(r#"{{"cmd":"notes","s":"{s}","text":"checked"}}"#));
    let back = Pres::open(&p.export(&src).unwrap()).unwrap();
    assert!(back.view(0).contains("checked"));
}
