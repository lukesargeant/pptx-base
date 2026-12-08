//! Helpers shared by the integration tests.
#![allow(dead_code)]

use pptx_base_engine::json::Json;
use pptx_base_engine::pres::Pres;
use pptx_base_engine::zip::Zip;

pub const FIXTURES: &[&str] = &["rich.pptx", "renamed.pptx", "unsupported.pptx"];

pub fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).expect("fixture (run make_fixtures.py)")
}

pub fn view(p: &Pres) -> Json {
    Json::parse(&p.view(0)).expect("the view is JSON")
}

/// Run a command from JSON text; returns its result as JSON.
pub fn cmd(p: &mut Pres, text: &str) -> Json {
    let done = p.command(&Json::parse(text).expect("command JSON")).unwrap_or_else(|e| panic!("{text}: {e}"));
    Json::parse(&done.json()).expect("result JSON")
}

/// Parts whose content differs between two packages (added and removed too).
pub fn changed_parts(a: &[u8], b: &[u8]) -> Vec<String> {
    let (za, zb) = (Zip::open(a).unwrap(), Zip::open(b).unwrap());
    let mut out = Vec::new();
    for n in &za.order {
        if !zb.has(n) || za.read(n).unwrap() != zb.read(n).unwrap() {
            out.push(n.clone());
        }
    }
    for n in &zb.order {
        if !za.has(n) {
            out.push(n.clone());
        }
    }
    out
}

pub fn part(bytes: &[u8], name: &str) -> String {
    String::from_utf8(Zip::open(bytes).unwrap().read(name).unwrap()).unwrap()
}

pub fn ids(p: &Pres) -> Vec<String> {
    p.slides.iter().map(|s| s.id.clone()).collect()
}

/// A slide's shapes from the view.
pub fn shapes(p: &Pres, slide: usize) -> Vec<Json> {
    let s = &p.slides[slide];
    Json::parse(&p.slide_view(s)).unwrap().get("shapes").unwrap().arr().unwrap().to_vec()
}

/// The index of the shape with this name on a slide.
pub fn shape_named(p: &Pres, slide: usize, name: &str) -> usize {
    shapes(p, slide).iter().position(|s| s.get("name").and_then(Json::str) == Some(name)).unwrap_or_else(|| panic!("no shape {name}"))
}

/// All the text of a shape's view, paragraphs joined by newlines.
pub fn shape_text(shape: &Json) -> String {
    let paras = shape.get("text").and_then(|t| t.get("paras")).and_then(Json::arr).unwrap_or_default();
    paras.iter().map(|p| p.get("runs").and_then(Json::arr).unwrap_or_default().iter().filter_map(|r| r.get("t").and_then(Json::str)).collect::<String>()).collect::<Vec<_>>().join("\n")
}

/// `bytes` with some parts changed by `f(name, content)`.
pub fn with_parts(bytes: &[u8], f: impl Fn(&str, Vec<u8>) -> Vec<u8>) -> Vec<u8> {
    let z = Zip::open(bytes).unwrap();
    let mut w = pptx_base_engine::zip::ZipWriter::new();
    for name in &z.order {
        w.add(name, &f(name, z.read(name).unwrap()));
    }
    w.finish()
}

/// XML parts with a byte order mark in front, as some tools write them.
pub fn with_byte_order_marks(bytes: &[u8]) -> Vec<u8> {
    with_parts(bytes, |name, b| if name.ends_with(".xml") { [&[0xEF, 0xBB, 0xBF][..], &b].concat() } else { b })
}
