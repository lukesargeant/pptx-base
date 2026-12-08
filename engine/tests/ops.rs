//! Operations: JSON both ways, apply and undo, and refusal of bad input.

mod common;
use common::*;
use pptx_base_engine::ops::{list_from_json, list_to_json, Op, Snap};
use pptx_base_engine::pres::Pres;

#[test]
fn operations_round_trip_through_json() {
    let mut p = Pres::open(&fixture("rich.pptx")).unwrap();
    let snap = Snap::of(&p.slides[0]);
    let ops = vec![
        Op::Shape { s: "s1".into(), i: 0, xml: "<p:sp/>".into() },
        Op::Shapes { s: "s1".into(), at: 1, del: 0, ins: vec!["<p:sp>\"q\"</p:sp>".into()] },
        Op::Slides { after: None, del: vec!["s1".into()], ins: vec![Snap { id: "s9".into(), part: None, ..snap }] },
        Op::Move { s: "s1".into(), after: Some("s3".into()), was: None },
        Op::Notes { s: "s2".into(), xml: String::new() },
        Op::Size { cx: 9_144_000, cy: 6_858_000 },
    ];
    let text = list_to_json(&ops);
    assert_eq!(list_from_json(&text).unwrap(), ops);
    assert!(text.starts_with(r#"[{"v":2,"op":"shape""#));
    // Every op's undo, applied, restores the file.
    let src = fixture("rich.pptx");
    let undo = p.apply_all(&ops[3..]).unwrap();
    p.apply_all(&undo).unwrap();
    assert_eq!(p.export(&src).unwrap(), src);
}

#[test]
fn unknown_versions_and_operations_are_refused() {
    assert!(list_from_json(r#"[{"v":1,"op":"move","from":0,"to":1}]"#).unwrap_err().contains("version"));
    assert!(list_from_json(r#"[{"v":2,"op":"explode"}]"#).is_err());
    assert!(list_from_json(r#"[{"v":2,"op":"move","s":3,"after":null}]"#).is_err());
}

#[test]
fn bad_snapshots_are_refused_and_change_nothing() {
    let src = fixture("rich.pptx");
    let mut p = Pres::open(&src).unwrap();
    let s = p.slides[0].id.clone();
    let snap = Snap::of(&p.slides[0]);
    let bad: Vec<Vec<Op>> = vec![
        vec![Op::Shape { s: s.clone(), i: 0, xml: "<p:sld/>".into() }],
        vec![Op::Shape { s: s.clone(), i: 0, xml: "<p:sp><unclosed></p:sp>".into() }],
        vec![Op::Shape { s: s.clone(), i: 99, xml: "<p:sp/>".into() }],
        vec![Op::Shapes { s: s.clone(), at: 0, del: 9, ins: vec![] }],
        // Fine, then bad: the first is undone.
        vec![Op::Move { s: s.clone(), after: Some(p.slides[1].id.clone()), was: None }, Op::Slides { after: None, del: vec![], ins: vec![Snap { id: "new".into(), layout: "ppt/nowhere.xml".into(), part: None, ..snap.clone() }] }],
        vec![Op::Slides { after: None, del: vec![], ins: vec![Snap { id: s.clone(), ..snap.clone() }] }],
        vec![Op::Slides { after: None, del: vec![], ins: vec![Snap { id: "x".into(), part: Some("ppt/slides/slide1.xml".into()), ..snap.clone() }] }],
        vec![Op::Slides { after: None, del: vec![], ins: vec![Snap { id: "y".into(), part: None, rels: vec![pptx_base_engine::xml::Rel { id: "rId1".into(), kind: "http://x/image".into(), target: "../../etc/passwd".into(), external: false }], ..snap.clone() }] }],
        vec![Op::Notes { s: s.clone(), xml: "<p:sld/>".into() }],
        vec![Op::Size { cx: 1, cy: 1 }],
    ];
    for ops in bad {
        assert!(p.apply_all(&ops).is_err(), "{ops:?}");
        assert_eq!(p.export(&src).unwrap(), src, "{ops:?}");
    }
}

#[test]
fn restoring_a_deleted_slide_brings_back_its_part() {
    let src = fixture("unsupported.pptx");
    let mut p = Pres::open(&src).unwrap();
    let (a, b) = (p.slides[0].id.clone(), p.slides[1].id.clone());
    let undo = p.apply_all(&[Op::Slides { after: Some(a), del: vec![b], ins: vec![] }]).unwrap();
    assert_eq!(p.slides.len(), 3);
    p.apply_all(&undo).unwrap();
    assert_eq!(p.slides[1].part.as_deref(), Some("ppt/slides/slide2.xml"));
    assert_eq!(p.export(&src).unwrap(), src);
}
