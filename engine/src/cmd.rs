//! Editor commands: what the editor asks for (type here, move these shapes,
//! duplicate that slide), turned into operations and applied. Each returns
//! the operations, their undo, and where the selection goes.

use crate::json::{push_str, Json};
use crate::ops::{Op, Snap};
use crate::pres::{ns_prefix, Pres, NS_A, NS_P};
use crate::shape::{check_item, items, slide_tree};
use crate::text::Body;
use crate::xml::{esc_attr, parse, splice, Node};

/// A command's result.
pub struct Done {
    pub ops: Vec<Op>,
    pub undo: Vec<Op>,
    /// Where the selection goes, as JSON (`null`: leave it).
    pub sel: String,
}

impl Done {
    pub fn json(&self) -> String {
        format!(r#"{{"ops":{},"undo":{},"sel":{}}}"#, crate::ops::list_to_json(&self.ops), crate::ops::list_to_json(&self.undo), self.sel)
    }
}

/// Preset shapes the editor inserts (and draws).
pub const PRESETS: &[&str] = &[
    "rect", "roundRect", "ellipse", "triangle", "rtTriangle", "diamond", "parallelogram", "trapezoid", "pentagon", "hexagon", "octagon", "rightArrow", "leftArrow", "upArrow", "downArrow", "star5", "chevron", "homePlate", "plus", "line",
];

fn pos(j: &Json, k: &str) -> Result<(usize, usize), String> {
    let v = j.get(k).ok_or_else(|| format!("expected {k}"))?;
    Ok((v.u("p")? as usize, v.u("o")? as usize))
}

fn emu(j: &Json, k: &str) -> Result<f64, String> {
    match j.get(k).and_then(Json::num) {
        Some(v) if v.abs() <= 51_206_400.0 * 4.0 => Ok(v),
        _ => Err(format!("expected a position or size \"{k}\" in EMU")),
    }
}

fn caret_sel(s: &str, i: usize, cell: Option<(usize, usize)>, at: (usize, usize)) -> String {
    let mut o = String::from("{\"s\":");
    push_str(&mut o, s);
    o.push_str(&format!(",\"i\":[{i}]"));
    if let Some((r, c)) = cell {
        o.push_str(&format!(",\"cell\":[{r},{c}]"));
    }
    o.push_str(&format!(",\"caret\":{{\"p\":{},\"o\":{}}}}}", at.0, at.1));
    o
}

fn shapes_sel(s: &str, ids: &[usize]) -> String {
    let mut o = String::from("{\"s\":");
    push_str(&mut o, s);
    o.push_str(&format!(",\"i\":[{}]}}", ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",")));
    o
}

fn slide_sel(s: &str) -> String {
    let mut o = String::from("{\"s\":");
    push_str(&mut o, s);
    o.push_str(",\"i\":[]}");
    o
}

/// The element to read a text body from: a shape's, or a table cell's.
fn text_holder(root: &Node, cell: Option<(usize, usize)>) -> Option<&Node> {
    match cell {
        None => Some(root),
        Some((r, c)) => root.find("tbl")?.children.iter().filter(|x| x.is("tr")).nth(r)?.children.iter().filter(|x| x.is("tc")).nth(c),
    }
}

/// Run `f` on a shape's (or cell's) text body, adding one if the shape has none.
fn with_body<R>(xml: &str, cell: Option<(usize, usize)>, f: impl FnOnce(&mut Body) -> Result<R, String>) -> Result<(String, R), String> {
    let root = parse(xml)?;
    let holder = text_holder(&root, cell).ok_or("no such table cell")?;
    let mut src = xml.to_string();
    if holder.child("txBody").is_none() {
        if cell.is_some() || !root.is("sp") {
            return Err("this shape holds no text".into());
        }
        let p = crate::xml::prefix(&root.name);
        let a = crate::shape::a_prefix(&root);
        let tb = format!(r#"<{p}:txBody><{a}:bodyPr rtlCol="0" anchor="ctr"/><{a}:lstStyle/><{a}:p><{a}:pPr algn="ctr"/><{a}:endParaRPr lang="en-US" dirty="0"/></{a}:p></{p}:txBody>"#);
        let at = root.child("extLst").map_or(root.close_start, |e| e.start);
        src = splice(xml, vec![(at, at, tb)]);
    }
    let root = parse(&src)?;
    let holder = text_holder(&root, cell).ok_or("no such table cell")?;
    let tb = holder.child("txBody").ok_or("no text body")?;
    let mut body = Body::read(&src, tb);
    let r = f(&mut body)?;
    Ok((body.write_into(&src), r))
}

/// Namespace declarations a new shape needs where the slide's root uses other prefixes.
fn with_ns(root: &Node, xml: &str) -> String {
    let mut decl = String::new();
    for (p, ns) in [("p", NS_P), ("a", NS_A), ("r", crate::package::REL)] {
        if ns_prefix(root, ns).as_deref() != Some(p) {
            decl.push_str(&format!(r#" xmlns:{p}="{ns}""#));
        }
    }
    if decl.is_empty() {
        return xml.to_string();
    }
    let at = xml.find([' ', '>', '/']).unwrap_or(xml.len());
    format!("{}{decl}{}", &xml[..at], &xml[at..])
}

fn xfrm_xml(x: f64, y: f64, w: f64, h: f64) -> String {
    format!(r#"<a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm>"#, x.round() as i64, y.round() as i64, w.round().max(0.0) as i64, h.round().max(0.0) as i64)
}

impl Pres {
    pub fn command(&mut self, j: &Json) -> Result<Done, String> {
        let s = |k: &str| j.s(k).map(str::to_string);
        let cell = match j.get("cell").and_then(Json::arr) {
            Some([r, c]) => Some((r.num().ok_or("bad cell")? as usize, c.num().ok_or("bad cell")? as usize)),
            _ => None,
        };
        let one = |j: &Json| -> Result<usize, String> {
            match j.get("i") {
                Some(Json::Num(_)) => j.u("i").map(|v| v as usize),
                Some(Json::Arr(a)) if a.len() == 1 => a[0].num().map(|v| v as usize).ok_or_else(|| "bad shape index".into()),
                _ => Err("expected one shape \"i\"".into()),
            }
        };
        let many = |j: &Json| -> Result<Vec<usize>, String> {
            match j.get("i") {
                Some(Json::Num(_)) => Ok(vec![j.u("i")? as usize]),
                Some(Json::Arr(a)) => a.iter().map(|v| v.num().filter(|n| *n >= 0.0 && n.fract() == 0.0).map(|n| n as usize).ok_or_else(|| "bad shape index".to_string())).collect(),
                _ => Err("expected shapes \"i\"".into()),
            }
        };
        let (ops, sel) = match j.s("cmd")? {
            "add_slide" => {
                let at = j.get("at").and_then(Json::num).map(|v| v as usize).unwrap_or(self.slides.len()).min(self.slides.len());
                let layout = match j.get("layout").and_then(Json::str) {
                    Some(l) => self.layout(l).ok_or("no such layout")?,
                    None => self.layouts.iter().find(|l| l.x.root.attr("type") == Some("obj")).unwrap_or(&self.layouts[0]),
                };
                let path = layout.x.path.clone();
                let xml = slide_from_layout(&layout.x.root);
                let id = self.new_id();
                let rel = crate::xml::Rel { id: "rId1".into(), kind: format!("{}/slideLayout", crate::package::REL), target: path.clone(), external: false };
                let after = at.checked_sub(1).map(|i| self.slides[i].id.clone());
                (vec![Op::Slides { after, del: vec![], ins: vec![Snap { id: id.clone(), xml, layout: path, rels: vec![rel], notes: String::new(), part: None }] }], slide_sel(&id))
            }
            "dup_slide" => {
                let at = self.index(&s("s")?)?;
                let src = &self.slides[at];
                let rels = src.rels.iter().filter(|r| !r.is("notesSlide") && !r.kind.ends_with("/comments") && !r.kind.ends_with("/comment")).cloned().collect();
                let snap = Snap { id: String::new(), xml: src.xml.clone(), layout: src.layout.clone(), rels, notes: src.notes.clone(), part: None };
                let id = self.new_id();
                let after = Some(self.slides[at].id.clone());
                (vec![Op::Slides { after, del: vec![], ins: vec![Snap { id: id.clone(), ..snap }] }], slide_sel(&id))
            }
            "del_slide" => {
                let at = self.index(&s("s")?)?;
                if self.slides.len() == 1 {
                    return Err("a presentation keeps at least one slide".into());
                }
                let next = self.slides.get(at + 1).or_else(|| self.slides.get(at.wrapping_sub(1))).map(|s| s.id.clone()).unwrap_or_default();
                let after = at.checked_sub(1).map(|i| self.slides[i].id.clone());
                (vec![Op::Slides { after, del: vec![self.slides[at].id.clone()], ins: vec![] }], slide_sel(&next))
            }
            "move_slide" => {
                let from = self.index(&s("s")?)?;
                let to = (j.u("to")? as usize).min(self.slides.len() - 1);
                if from == to {
                    return Ok(Done { ops: vec![], undo: vec![], sel: "null".into() });
                }
                // After the slide that will be just before it once it has moved.
                let rest: Vec<&str> = self.slides.iter().map(|x| x.id.as_str()).filter(|id| *id != self.slides[from].id).collect();
                let after = to.checked_sub(1).map(|i| rest[i].to_string());
                let was = from.checked_sub(1).map(|i| self.slides[i].id.clone());
                (vec![Op::Move { s: s("s")?, after, was }], slide_sel(&s("s")?))
            }
            "xfrm" => {
                let sid = s("s")?;
                let slide = self.slide(&sid)?;
                let (_, tree) = slide_tree(&slide.xml)?;
                let it = items(&tree);
                let mut ops = Vec::new();
                let mut ids = Vec::new();
                for item in j.a("items")? {
                    let i = item.u("i")? as usize;
                    let n = it.get(i).ok_or("no such shape")?;
                    let xml = crate::shape::set_xfrm(n.xml(&slide.xml), emu(item, "x")?, emu(item, "y")?, emu(item, "w")?.max(0.0), emu(item, "h")?.max(0.0))?;
                    ops.push(Op::Shape { s: sid.clone(), i, xml });
                    ids.push(i);
                }
                (ops, shapes_sel(&sid, &ids))
            }
            "insert" | "delete" => {
                let sid = s("s")?;
                let i = one(j)?;
                let xml = self.item_xml(&sid, i)?;
                let (from, to) = (pos(j, "from")?, pos(j, "to")?);
                let text = if j.s("cmd")? == "insert" { j.s("text")?.replace("\r\n", "\n").replace('\r', "\n") } else { String::new() };
                let (new, caret) = with_body(&xml, cell, |b| {
                    b.delete(from, to);
                    let start = from.min(to);
                    Ok(if text.is_empty() { start } else { b.insert(start, &text) })
                })?;
                (vec![Op::Shape { s: sid.clone(), i, xml: new }], caret_sel(&sid, i, cell, caret))
            }
            "format" | "para" => {
                let sid = s("s")?;
                let set = j.get("set").ok_or("expected set")?;
                let range = match (j.get("from"), j.get("to")) {
                    (Some(_), Some(_)) => Some((pos(j, "from")?, pos(j, "to")?)),
                    _ => None,
                };
                let ids = if range.is_some() { vec![one(j)?] } else { many(j)? };
                let is_format = j.s("cmd")? == "format";
                let mut ops = Vec::new();
                for &i in &ids {
                    let mut xml = self.item_xml(&sid, i)?;
                    let root = parse(&xml)?;
                    // A table formatted as a whole formats every cell.
                    let cells: Vec<Option<(usize, usize)>> = match (cell, range, root.find("tbl")) {
                        (None, None, Some(t)) => t.children.iter().filter(|r| r.is("tr")).enumerate().flat_map(|(r, row)| row.children.iter().filter(|c| c.is("tc")).enumerate().map(move |(c, _)| Some((r, c)))).collect(),
                        _ => vec![cell],
                    };
                    for c in cells {
                        if c.is_none() && root.child("txBody").is_none() {
                            continue;
                        }
                        xml = with_body(&xml, c, |b| if is_format { b.format(range, set) } else { b.para(range.map(|(a, b)| (a.0, b.0)), set) })?.0;
                    }
                    ops.push(Op::Shape { s: sid.clone(), i, xml });
                }
                (ops, "null".into())
            }
            "add_shape" => {
                let sid = s("s")?;
                let kind = j.s("kind")?;
                let (x, y, w, h) = (emu(j, "x")?, emu(j, "y")?, emu(j, "w")?.max(0.0), emu(j, "h")?.max(0.0));
                let slide = self.slide(&sid)?;
                let root = parse(&slide.xml)?;
                let id = self.shape_id(&root);
                let xf = xfrm_xml(x, y, w, h);
                let style = r#"<p:style><a:lnRef idx="2"><a:schemeClr val="accent1"><a:shade val="50000"/></a:schemeClr></a:lnRef><a:fillRef idx="1"><a:schemeClr val="accent1"/></a:fillRef><a:effectRef idx="0"><a:schemeClr val="accent1"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></p:style>"#;
                let xml = match kind {
                    "text" => format!(r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="TextBox {}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr>{xf}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap="square" rtlCol="0"><a:spAutoFit/></a:bodyPr><a:lstStyle/><a:p><a:endParaRPr lang="en-US" dirty="0"/></a:p></p:txBody></p:sp>"#, id - 1),
                    "line" => format!(r#"<p:cxnSp><p:nvCxnSpPr><p:cNvPr id="{id}" name="Straight Connector {}"/><p:cNvCxnSpPr/><p:nvPr/></p:nvCxnSpPr><p:spPr>{xf}<a:prstGeom prst="line"><a:avLst/></a:prstGeom></p:spPr><p:style><a:lnRef idx="1"><a:schemeClr val="accent1"/></a:lnRef><a:fillRef idx="0"><a:schemeClr val="accent1"/></a:fillRef><a:effectRef idx="0"><a:schemeClr val="accent1"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="tx1"/></a:fontRef></p:style></p:cxnSp>"#, id - 1),
                    k if PRESETS.contains(&k) => format!(r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{} {}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{xf}<a:prstGeom prst="{k}"><a:avLst/></a:prstGeom></p:spPr>{style}<p:txBody><a:bodyPr rtlCol="0" anchor="ctr"/><a:lstStyle/><a:p><a:pPr algn="ctr"/><a:endParaRPr lang="en-US" dirty="0"/></a:p></p:txBody></p:sp>"#, shape_name(k), id - 1),
                    _ => return Err("unknown shape".into()),
                };
                let at = self.shape_count(&sid)?;
                (vec![Op::Shapes { s: sid.clone(), at, del: 0, ins: vec![with_ns(&root, &xml)] }], shapes_sel(&sid, &[at]))
            }
            "add_image" => {
                let sid = s("s")?;
                let media = j.s("media")?;
                if !self.media.iter().any(|m| m.rid == media) {
                    return Err("no such picture; add it with add_media first".into());
                }
                let (x, y, w, h) = (emu(j, "x")?, emu(j, "y")?, emu(j, "w")?.max(0.0), emu(j, "h")?.max(0.0));
                let name: String = j.get("name").and_then(Json::str).unwrap_or("").chars().take(128).collect();
                let slide = self.slide(&sid)?;
                let root = parse(&slide.xml)?;
                let id = self.shape_id(&root);
                let xml = format!(
                    r#"<p:pic><p:nvPicPr><p:cNvPr id="{id}" name="Picture {}" descr="{}"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="{}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
                    id - 1,
                    esc_attr(&name),
                    esc_attr(media),
                    xfrm_xml(x, y, w, h)
                );
                let at = self.shape_count(&sid)?;
                (vec![Op::Shapes { s: sid.clone(), at, del: 0, ins: vec![with_ns(&root, &xml)] }], shapes_sel(&sid, &[at]))
            }
            "del_shapes" => {
                let sid = s("s")?;
                let mut ids = many(j)?;
                ids.sort_unstable();
                ids.dedup();
                let n = self.shape_count(&sid)?;
                if ids.iter().any(|&i| i >= n) {
                    return Err("no such shape".into());
                }
                (ids.iter().rev().map(|&i| Op::Shapes { s: sid.clone(), at: i, del: 1, ins: vec![] }).collect(), slide_sel(&sid))
            }
            "dup_shapes" => {
                let sid = s("s")?;
                let mut ids = many(j)?;
                ids.sort_unstable();
                ids.dedup();
                let slide = self.slide(&sid)?;
                let (root, tree) = slide_tree(&slide.xml)?;
                let it = items(&tree);
                let mut next = self.shape_id(&root) - 1;
                let mut copies = Vec::new();
                for &i in &ids {
                    let n = it.get(i).ok_or("no such shape")?;
                    let mut xml = n.xml(&slide.xml).to_string();
                    next += 1;
                    xml = crate::shape::set_id(&xml, next)?;
                    if let Some(x) = crate::shape::xfrm(n) {
                        xml = crate::shape::set_xfrm(&xml, x.x + 228_600.0, x.y + 228_600.0, x.w, x.h)?;
                    }
                    check_item(&xml)?;
                    copies.push(xml);
                }
                let at = it.len();
                let new_ids: Vec<usize> = (at..at + copies.len()).collect();
                (vec![Op::Shapes { s: sid.clone(), at, del: 0, ins: copies }], shapes_sel(&sid, &new_ids))
            }
            "style" => {
                let sid = s("s")?;
                let mut ops = Vec::new();
                let ids = many(j)?;
                for &i in &ids {
                    let mut xml = self.item_xml(&sid, i)?;
                    let kind = parse(&xml)?.local().to_string();
                    if let Some(f) = j.get("fill") {
                        if kind != "cxnSp" && kind != "graphicFrame" {
                            xml = crate::shape::set_fill(&xml, f.str())?;
                        }
                    }
                    let line = j.get("line").and_then(Json::str);
                    let lw = j.get("lineW").and_then(Json::num);
                    if (line.is_some() || lw.is_some()) && matches!(kind.as_str(), "sp" | "pic" | "cxnSp") {
                        xml = crate::shape::set_line(&xml, line, lw)?;
                    }
                    ops.push(Op::Shape { s: sid.clone(), i, xml });
                }
                (ops, "null".into())
            }
            "order" => {
                let sid = s("s")?;
                let i = one(j)?;
                let n = self.shape_count(&sid)?;
                if i >= n {
                    return Err("no such shape".into());
                }
                let to = match j.s("to")? {
                    "front" => n - 1,
                    "back" => 0,
                    "forward" => (i + 1).min(n - 1),
                    "backward" => i.saturating_sub(1),
                    _ => return Err("to is front, back, forward or backward".into()),
                };
                if to == i {
                    return Ok(Done { ops: vec![], undo: vec![], sel: "null".into() });
                }
                let xml = self.item_xml(&sid, i)?;
                (vec![Op::Shapes { s: sid.clone(), at: i, del: 1, ins: vec![] }, Op::Shapes { s: sid.clone(), at: to, del: 0, ins: vec![xml] }], shapes_sel(&sid, &[to]))
            }
            "notes" => {
                let sid = s("s")?;
                let text = j.s("text")?.replace("\r\n", "\n");
                let old = self.slide(&sid)?.notes.clone();
                if Pres::notes_text(&old) == text {
                    return Ok(Done { ops: vec![], undo: vec![], sel: "null".into() });
                }
                let xml = crate::pres::set_notes(&old, &text)?;
                (vec![Op::Notes { s: sid, xml }], "null".into())
            }
            "size" => (vec![Op::Size { cx: j.u("cx")? as i64, cy: j.u("cy")? as i64 }], "null".into()),
            c => return Err(format!("unknown command {c}")),
        };
        let undo = self.apply_all(&ops)?;
        Ok(Done { ops, undo, sel })
    }

    fn item_xml(&self, s: &str, i: usize) -> Result<String, String> {
        let slide = self.slide(s)?;
        let (_, tree) = slide_tree(&slide.xml)?;
        Ok(items(&tree).get(i).ok_or("no such shape")?.xml(&slide.xml).to_string())
    }

    fn shape_count(&self, s: &str) -> Result<usize, String> {
        let (_, tree) = slide_tree(&self.slide(s)?.xml)?;
        Ok(items(&tree).len())
    }

    /// A shape's (or table cell's) text with positions, for copying.
    pub fn text_of(&self, s: &str, i: usize, cell: Option<(usize, usize)>, from: (usize, usize), to: (usize, usize)) -> Result<String, String> {
        let xml = self.item_xml(s, i)?;
        let root = parse(&xml)?;
        let tb = text_holder(&root, cell).and_then(|h| h.child("txBody")).ok_or("no text")?;
        let b = Body::read(&xml, tb);
        let (a, z) = if from <= to { (from, to) } else { (to, from) };
        let mut out = Vec::new();
        for (k, p) in b.paras.iter().enumerate().take(z.0 + 1).skip(a.0) {
            let t: Vec<u16> = p.plain().encode_utf16().collect();
            let s = if k == a.0 { a.1.min(t.len()) } else { 0 };
            let e = if k == z.0 { z.1.min(t.len()) } else { t.len() };
            out.push(String::from_utf16_lossy(&t[s..e.max(s)]).replace('\u{b}', "\n"));
        }
        Ok(out.join("\n"))
    }
}

fn shape_name(prst: &str) -> &'static str {
    match prst {
        "rect" => "Rectangle",
        "roundRect" => "Rounded Rectangle",
        "ellipse" => "Oval",
        "triangle" => "Triangle",
        "rtTriangle" => "Right Triangle",
        "diamond" => "Diamond",
        "star5" => "Star",
        "rightArrow" | "leftArrow" | "upArrow" | "downArrow" => "Arrow",
        _ => "Shape",
    }
}

/// A new slide's XML: empty copies of the layout's content placeholders.
fn slide_from_layout(layout: &Node) -> String {
    let mut shapes = String::new();
    let mut id = 2;
    for sp in crate::shape::tree(layout).map(items).unwrap_or_default() {
        let Some(ph) = crate::shape::ph(sp) else { continue };
        let kind = ph.attr("type").unwrap_or("obj");
        if matches!(kind, "dt" | "ftr" | "sldNum" | "hdr") {
            continue;
        }
        let mut attrs = String::new();
        for k in ["type", "orient", "sz", "idx"] {
            if let Some(v) = ph.attr(k).filter(|v| v.len() < 16 && v.chars().all(|c| c.is_ascii_alphanumeric())) {
                attrs.push_str(&format!(r#" {k}="{v}""#));
            }
        }
        let name = crate::shape::cnvpr(sp).and_then(|c| c.attr("name")).unwrap_or("Placeholder");
        shapes.push_str(&format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph{attrs}/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US" dirty="0"/></a:p></p:txBody></p:sp>"#,
            esc_attr(name)
        ));
        id += 1;
    }
    crate::template::slide_xml(&shapes)
}
