//! Shapes in a shape tree (`p:spTree`): what kind each is, where it sits,
//! and edits to its position, fill and outline that splice its XML.
//!
//! A slide's shapes are the children of its `p:spTree` other than the
//! group's own properties: `p:sp`, `p:pic`, `p:grpSp`, `p:graphicFrame`,
//! `p:cxnSp`, and anything else (`mc:AlternateContent`, `p:contentPart`)
//! kept as an opaque item. Operations address them by index.

use crate::el::{attr_num, set_attrs, set_child};
use crate::xml::{parse, prefix, splice, Node};

/// spTree children that aren't shapes.
const NOT_SHAPES: &[&str] = &["nvGrpSpPr", "grpSpPr", "extLst"];

/// The shape tree's shapes (top-level items), in drawing order.
pub fn items(tree: &Node) -> Vec<&Node> {
    tree.children.iter().filter(|c| !NOT_SHAPES.contains(&c.local())).collect()
}

/// A slide's (or layout's, master's) shape tree.
pub fn tree(root: &Node) -> Option<&Node> {
    root.child("cSld")?.child("spTree")
}

/// The spTree element of a slide's XML, parsed.
pub fn slide_tree(xml: &str) -> Result<(Node, Node), String> {
    let root = parse(xml)?;
    let t = tree(&root).ok_or("the slide has no shape tree")?.clone();
    Ok((root, t))
}

/// Children of `p:spPr` in schema order.
pub const SPPR_ORDER: &[&str] = &["xfrm", "custGeom", "prstGeom", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "ln", "effectLst", "effectDag", "scene3d", "sp3d", "extLst"];
/// Children of `a:ln` in schema order.
pub const LN_ORDER: &[&str] = &["noFill", "solidFill", "gradFill", "pattFill", "prstDash", "custDash", "round", "bevel", "miter", "headEnd", "tailEnd", "extLst"];
pub const FILLS: &[&str] = &["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];

/// A position and size in EMU, with rotation (degrees) and flips.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Xfrm {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub rot: f64,
    pub fh: bool,
    pub fv: bool,
    /// A group's child coordinate space: offset and extent.
    pub ch: Option<(f64, f64, f64, f64)>,
}

/// The element holding a shape's `a:xfrm`: `p:spPr`, a group's `p:grpSpPr`,
/// or the graphic frame itself (`p:xfrm`).
pub fn xfrm_holder(shape: &Node) -> Option<&Node> {
    match shape.local() {
        "graphicFrame" => Some(shape),
        "grpSp" => shape.child("grpSpPr"),
        _ => shape.child("spPr"),
    }
}

pub fn read_xfrm(x: &Node) -> Xfrm {
    let off = x.child("off");
    let ext = x.child("ext");
    let n = |e: Option<&Node>, k: &str| e.and_then(|e| attr_num(e, k)).unwrap_or(0.0);
    let ch = match (x.child("chOff"), x.child("chExt")) {
        (Some(o), Some(e)) => Some((n(Some(o), "x"), n(Some(o), "y"), n(Some(e), "cx"), n(Some(e), "cy"))),
        _ => None,
    };
    Xfrm {
        x: n(off, "x"),
        y: n(off, "y"),
        w: n(ext, "cx"),
        h: n(ext, "cy"),
        rot: attr_num(x, "rot").unwrap_or(0.0) / 60_000.0,
        fh: crate::el::attr_bool(x, "flipH").unwrap_or(false),
        fv: crate::el::attr_bool(x, "flipV").unwrap_or(false),
        ch,
    }
}

/// The shape's own transform, if it has one (placeholders often inherit theirs).
pub fn xfrm(shape: &Node) -> Option<Xfrm> {
    xfrm_holder(shape)?.child("xfrm").filter(|x| x.child("off").is_some() && x.child("ext").is_some()).map(read_xfrm)
}

/// The `a:` prefix in use around `n` (from its descendants), defaulting to `a`.
pub fn a_prefix(shape: &Node) -> String {
    fn walk(n: &Node) -> Option<String> {
        for c in &n.children {
            if matches!(c.local(), "xfrm" | "off" | "prstGeom" | "bodyPr" | "spLocks" | "picLocks" | "graphic" | "blip") && !(c.local() == "xfrm" && n.local() == "graphicFrame") {
                return Some(prefix(&c.name).to_string());
            }
            if let Some(p) = walk(c) {
                return Some(p);
            }
        }
        None
    }
    walk(shape).filter(|p| !p.is_empty()).unwrap_or_else(|| "a".into())
}

/// Set a shape's position and size (EMU, rounded), keeping rotation, flips
/// and a group's child space. Adds the transform if the shape inherited it.
pub fn set_xfrm(xml: &str, x: f64, y: f64, w: f64, h: f64) -> Result<String, String> {
    let root = parse(xml)?;
    let holder = xfrm_holder(&root).ok_or("this shape can't be moved")?;
    let (x, y, w, h) = (x.round() as i64, y.round() as i64, w.round().max(0.0) as i64, h.round().max(0.0) as i64);
    let (xs, ys, ws, hs) = (x.to_string(), y.to_string(), w.to_string(), h.to_string());
    let a = a_prefix(&root);
    match holder.child("xfrm") {
        Some(xf) if xf.child("off").is_some() && xf.child("ext").is_some() => {
            let off = xf.child("off").unwrap_or(xf);
            let ext = xf.child("ext").unwrap_or(xf);
            Ok(splice(
                xml,
                vec![
                    (off.start, off.end, set_attrs(off.xml(xml), &[("x", Some(&xs)), ("y", Some(&ys))])?),
                    (ext.start, ext.end, set_attrs(ext.xml(xml), &[("cx", Some(&ws)), ("cy", Some(&hs))])?),
                ],
            ))
        }
        other => {
            let xp = if root.is("graphicFrame") { prefix(&root.name).to_string() } else { a.clone() };
            let new = format!(r#"<{xp}:xfrm><{a}:off x="{xs}" y="{ys}"/><{a}:ext cx="{ws}" cy="{hs}"/></{xp}:xfrm>"#);
            if let Some(o) = other {
                return Ok(splice(xml, vec![(o.start, o.end, new)]));
            }
            if root.is("graphicFrame") {
                // p:xfrm follows p:nvGraphicFramePr.
                let after = root.child("nvGraphicFramePr").map(|n| n.end).ok_or("graphic frame without properties")?;
                return Ok(splice(xml, vec![(after, after, new)]));
            }
            let held = holder.xml(xml);
            let edited = set_child(held, SPPR_ORDER, &[], Some(&new))?;
            Ok(splice(xml, vec![(holder.start, holder.end, edited)]))
        }
    }
}

/// Set (or remove, with `None`) a shape's fill: six hex digits, or `"none"`.
pub fn set_fill(xml: &str, fill: Option<&str>) -> Result<String, String> {
    let root = parse(xml)?;
    let holder = match root.local() {
        "sp" | "pic" => root.child("spPr"),
        "grpSp" => root.child("grpSpPr"),
        _ => None,
    }
    .ok_or("this shape has no fill")?;
    let a = a_prefix(&root);
    let new = match fill {
        None => None,
        Some("none") => Some(format!("<{a}:noFill/>")),
        Some(h) => Some(format!(r#"<{a}:solidFill><{a}:srgbClr val="{}"/></{a}:solidFill>"#, crate::color::hex6(h).ok_or("fill must be six hex digits or none")?)),
    };
    let edited = set_child(holder.xml(xml), SPPR_ORDER, FILLS, new.as_deref())?;
    Ok(splice(xml, vec![(holder.start, holder.end, edited)]))
}

/// Set a shape's outline: colour (hex, `"none"`, or keep with `None`) and
/// width in EMU (keep with `None`).
pub fn set_line(xml: &str, color: Option<&str>, width: Option<f64>) -> Result<String, String> {
    let root = parse(xml)?;
    let holder = match root.local() {
        "sp" | "pic" | "cxnSp" => root.child("spPr"),
        _ => None,
    }
    .ok_or("this shape has no outline")?;
    let a = a_prefix(&root);
    let held = holder.xml(xml).to_string();
    let hn = parse(&held)?;
    let mut ln = hn.child("ln").map(|l| l.xml(&held).to_string()).unwrap_or_else(|| format!("<{a}:ln/>"));
    if let Some(c) = color {
        let fill = match c {
            "none" => format!("<{a}:noFill/>"),
            h => format!(r#"<{a}:solidFill><{a}:srgbClr val="{}"/></{a}:solidFill>"#, crate::color::hex6(h).ok_or("line must be six hex digits or none")?),
        };
        ln = set_child(&ln, LN_ORDER, &["noFill", "solidFill", "gradFill", "pattFill"], Some(&fill))?;
    }
    if let Some(w) = width {
        if !(0.0..=20.0 * 12_700.0).contains(&w) {
            return Err("line width must be 0 to 20 points".into());
        }
        ln = crate::el::set_attr(&ln, "w", Some(&(w.round() as i64).to_string()))?;
    }
    let edited = set_child(&held, SPPR_ORDER, &["ln"], Some(&ln))?;
    Ok(splice(xml, vec![(holder.start, holder.end, edited)]))
}

/// The shape's non-visual properties (`p:cNvPr`): id and name.
pub fn cnvpr(shape: &Node) -> Option<&Node> {
    shape.children.iter().find(|c| c.local().starts_with("nv")).and_then(|nv| nv.child("cNvPr"))
}

/// The placeholder (`p:ph`) a shape fills, if it's one.
pub fn ph(shape: &Node) -> Option<&Node> {
    shape.children.iter().find(|c| c.local().starts_with("nv")).and_then(|nv| nv.child("nvPr")).and_then(|p| p.child("ph"))
}

/// The highest shape id used anywhere in a slide's XML.
pub fn max_id(root: &Node) -> u32 {
    fn walk(n: &Node, m: &mut u32) {
        if n.is("cNvPr") {
            if let Some(v) = attr_num(n, "id") {
                *m = (*m).max(v.clamp(0.0, u32::MAX as f64) as u32);
            }
        }
        for c in &n.children {
            walk(c, m);
        }
    }
    let mut m = 1;
    walk(root, &mut m);
    m
}

/// Change a shape's `cNvPr` id (a copy pasted next to its original needs its own).
pub fn set_id(xml: &str, id: u32) -> Result<String, String> {
    let root = parse(xml)?;
    let c = cnvpr(&root).ok_or("shape without an id")?;
    Ok(splice(xml, vec![(c.start, c.end, crate::el::set_attr(c.xml(xml), "id", Some(&id.to_string()))?)]))
}

/// Whether XML is a single shape-tree item this engine accepts in operations.
pub fn check_item(xml: &str) -> Result<Node, String> {
    let n = parse(xml)?;
    if !matches!(n.local(), "sp" | "pic" | "grpSp" | "graphicFrame" | "cxnSp" | "AlternateContent" | "contentPart") {
        return Err(format!("{} isn't a shape", n.local()));
    }
    if n.end != xml.trim_end().len() || n.start != xml.len() - xml.trim_start().len() {
        return Err("a shape snapshot holds exactly one element".into());
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SP: &str = r#"<p:sp><p:nvSpPr><p:cNvPr id="4" name="Box"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm rot="5400000"><a:off x="10" y="20"/><a:ext cx="30" cy="40"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></p:spPr></p:sp>"#;

    #[test]
    fn transforms_read_and_set() {
        let n = parse(SP).unwrap();
        assert_eq!(xfrm(&n), Some(Xfrm { x: 10.0, y: 20.0, w: 30.0, h: 40.0, rot: 90.0, ..Default::default() }));
        let moved = set_xfrm(SP, 100.4, 200.0, 300.0, 400.0).unwrap();
        assert!(moved.contains(r#"<a:xfrm rot="5400000"><a:off x="100" y="200"/><a:ext cx="300" cy="400"/></a:xfrm>"#));
        // A placeholder that inherited its place gets a transform first in spPr.
        let ph = r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="T"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p/></p:txBody></p:sp>"#;
        assert!(set_xfrm(ph, 1.0, 2.0, 3.0, 4.0).unwrap().contains(r#"<p:spPr><a:xfrm><a:off x="1" y="2"/><a:ext cx="3" cy="4"/></a:xfrm></p:spPr>"#));
    }

    #[test]
    fn fills_and_lines_replace_their_elements() {
        let red = set_fill(SP, Some("ff0000")).unwrap();
        assert!(red.contains(r#"</a:prstGeom><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></p:spPr>"#));
        let none = set_fill(SP, Some("none")).unwrap();
        assert!(none.contains("<a:noFill/></p:spPr>"));
        let line = set_line(SP, Some("00FF00"), Some(25400.0)).unwrap();
        assert!(line.contains(r#"<a:ln w="25400"><a:solidFill><a:srgbClr val="00FF00"/></a:solidFill></a:ln></p:spPr>"#), "{line}");
        assert!(set_fill(SP, Some("red;x")).is_err());
    }

    #[test]
    fn items_are_checked() {
        assert!(check_item(SP).is_ok());
        assert!(check_item("<p:sld/>").is_err());
        assert!(check_item(&format!("{SP}{SP}")).is_err());
    }
}
