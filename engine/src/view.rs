//! The JSON the editor draws: each slide's background and shapes with
//! everything resolved (placeholder inheritance from layout and master,
//! theme colours and fonts, text styles, group transforms), so the browser
//! only lays out text and paints.
//!
//! Every value from the file that reaches the editor is checked here:
//! colours are six hex digits, numbers are finite, names in known sets.
//! Text goes out as text; the editor puts it in the DOM as text only.

use std::collections::HashMap;

use crate::color::{ClrMap, Ctx as Colors, Rgba};
use crate::el::{attr_bool, attr_num};
use crate::json::{num, push_str};
use crate::pres::{Layout, Master, Pres, Slide};
use crate::shape::{items, ph, read_xfrm, tree, xfrm};
use crate::text::{Body, Item};
use crate::xml::{parse, Node, Rel};

/// A small JSON object writer.
struct W(String);

impl W {
    fn new() -> W {
        W(String::from("{"))
    }
    fn key(&mut self, k: &str) {
        if self.0.len() > 1 {
            self.0.push(',');
        }
        push_str(&mut self.0, k);
        self.0.push(':');
    }
    fn s(&mut self, k: &str, v: &str) -> &mut Self {
        self.key(k);
        push_str(&mut self.0, v);
        self
    }
    fn n(&mut self, k: &str, v: f64) -> &mut Self {
        self.key(k);
        self.0.push_str(&num((v * 1000.0).round() / 1000.0));
        self
    }
    fn b(&mut self, k: &str, v: bool) -> &mut Self {
        self.key(k);
        self.0.push_str(if v { "true" } else { "false" });
        self
    }
    fn raw(&mut self, k: &str, v: &str) -> &mut Self {
        self.key(k);
        self.0.push_str(v);
        self
    }
    fn end(&mut self) -> String {
        self.0.push('}');
        std::mem::take(&mut self.0)
    }
}

fn color_json(c: &Rgba) -> String {
    let mut w = W::new();
    w.s("c", &c.hex);
    if c.a < 1.0 {
        w.n("a", c.a);
    }
    w.end()
}

/// A part shapes are read from: where its pictures' relationships are.
#[derive(Clone, Copy)]
struct Owner<'a> {
    /// What the editor passes back to ask for a picture: a slide id or a part path.
    key: &'a str,
    src: &'a str,
    rels: &'a [Rel],
}

impl Owner<'_> {
    fn rel(&self, id: &str) -> Option<&Rel> {
        self.rels.iter().find(|r| r.id == id)
    }
}

/// Maps child coordinates to slide coordinates: `x' = sx·x + tx`.
#[derive(Clone, Copy)]
struct Tf {
    sx: f64,
    sy: f64,
    tx: f64,
    ty: f64,
}

const ID: Tf = Tf { sx: 1.0, sy: 1.0, tx: 0.0, ty: 0.0 };

impl Tf {
    fn group(self, g: &crate::shape::Xfrm) -> Tf {
        let (cx, cy, cw, ch) = g.ch.unwrap_or((g.x, g.y, g.w, g.h));
        let sx = if cw > 0.0 { g.w / cw } else { 1.0 };
        let sy = if ch > 0.0 { g.h / ch } else { 1.0 };
        // Child point p maps to g.x + (p - cx)·sx in the group's parent space, then through self.
        Tf { sx: self.sx * sx, sy: self.sy * sy, tx: self.sx * (g.x - cx * sx) + self.tx, ty: self.sy * (g.y - cy * sy) + self.ty }
    }
}

/// Resolved run formatting.
#[derive(Clone, Debug)]
struct Rp {
    sz: f64,
    b: bool,
    i: bool,
    u: bool,
    s: bool,
    color: Option<Rgba>,
    font: Option<String>,
    baseline: f64,
    caps: bool,
}

impl Default for Rp {
    fn default() -> Self {
        Rp { sz: 1800.0, b: false, i: false, u: false, s: false, color: None, font: None, baseline: 0.0, caps: false }
    }
}

#[derive(Clone, Debug)]
enum Bu {
    None,
    Char(String),
    Num(String, i64),
}

/// Resolved paragraph formatting.
#[derive(Clone, Debug)]
struct Pp {
    algn: String,
    mar_l: f64,
    indent: f64,
    ln: Option<(bool, f64)>,
    bef: Option<(bool, f64)>,
    aft: Option<(bool, f64)>,
    bu: Bu,
    bu_font: Option<String>,
    bu_color: Option<Rgba>,
    bu_size: Option<f64>,
    rp: Rp,
}

impl Default for Pp {
    fn default() -> Self {
        Pp { algn: "l".into(), mar_l: 0.0, indent: 0.0, ln: None, bef: None, aft: None, bu: Bu::None, bu_font: None, bu_color: None, bu_size: None, rp: Rp::default() }
    }
}

/// Everything shapes on one slide are resolved against.
struct Ctx<'a> {
    p: &'a Pres,
    master: &'a Master,
    layout: &'a Layout,
    map: ClrMap,
}

fn spacing(n: &Node) -> Option<(bool, f64)> {
    if let Some(p) = n.child("spcPct") {
        return attr_num(p, "val").map(|v| (true, v / 100_000.0));
    }
    n.child("spcPts").and_then(|p| attr_num(p, "val")).map(|v| (false, v / 100.0))
}

/// Wingdings and Symbol bullets are private-use glyphs; show look-alikes.
fn bullet_char(c: &str, font: Option<&str>) -> String {
    let symbolic = font.is_some_and(|f| f.contains("Wingdings") || f == "Symbol" || f.contains("Webdings"));
    if !symbolic {
        return c.chars().take(2).collect();
    }
    match c {
        "§" => "▪",
        "Ø" => "➢",
        "ü" => "✔",
        "q" => "❑",
        "n" => "■",
        "l" => "●",
        "v" => "❖",
        "Ÿ" | "·" => "•",
        "Ü" => "➤",
        "o" => "□",
        _ => "•",
    }
    .to_string()
}

fn roman(mut n: i64, upper: bool) -> String {
    let table = [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")];
    let mut s = String::new();
    for (v, r) in table {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    if upper {
        s.to_uppercase()
    } else {
        s
    }
}

fn alpha(n: i64, upper: bool) -> String {
    let base = if upper { b'A' } else { b'a' };
    let k = ((n - 1).rem_euclid(26)) as u8;
    let reps = ((n - 1) / 26 + 1).clamp(1, 4) as usize;
    std::iter::repeat_n((base + k) as char, reps).collect()
}

/// The label of item `n` in an auto-numbering scheme.
fn number_label(scheme: &str, n: i64) -> String {
    let n = n.clamp(1, 9999);
    let (body, style) = if scheme.starts_with("roman") {
        (roman(n, scheme.starts_with("romanUc")), &scheme[7..])
    } else if scheme.starts_with("alpha") {
        (alpha(n, scheme.starts_with("alphaUc")), &scheme[7..])
    } else {
        (n.to_string(), scheme.strip_prefix("arabic").unwrap_or("Period"))
    };
    match style {
        "ParenR" => format!("{body})"),
        "ParenBoth" => format!("({body})"),
        "Plain" => body,
        "Minus" => format!("- {body} -"),
        _ => format!("{body}."),
    }
}

impl Ctx<'_> {
    fn colors(&self) -> Colors<'_> {
        Colors { scheme: &self.master.theme.scheme, map: &self.map, ph: None }
    }

    fn font(&self, f: &str) -> Option<String> {
        let name = match f {
            v if v.starts_with("+mj") => self.master.theme.major.as_str(),
            v if v.starts_with("+mn") => self.master.theme.minor.as_str(),
            v => v,
        };
        crate::text::font_ok(name).then(|| name.to_string())
    }

    /// A run properties element (`a:rPr`, `a:defRPr`, `a:endParaRPr`) over `rp`.
    fn run_props(&self, rp: &mut Rp, n: &Node) {
        if let Some(v) = attr_num(n, "sz").filter(|v| (100.0..=400_000.0).contains(v)) {
            rp.sz = v;
        }
        if let Some(v) = attr_bool(n, "b") {
            rp.b = v;
        }
        if let Some(v) = attr_bool(n, "i") {
            rp.i = v;
        }
        if let Some(v) = n.attr("u") {
            rp.u = v != "none";
        }
        if let Some(v) = n.attr("strike") {
            rp.s = v != "noStrike";
        }
        if let Some(v) = attr_num(n, "baseline").filter(|v| v.abs() <= 100_000.0) {
            rp.baseline = v / 1000.0;
        }
        if let Some(v) = n.attr("cap") {
            rp.caps = v == "all";
        }
        for c in &n.children {
            match c.local() {
                "solidFill" => rp.color = self.colors().first(c),
                "gradFill" => rp.color = c.find("gs").and_then(|gs| self.colors().first(gs)),
                "noFill" => rp.color = Some(Rgba { hex: "000000".into(), a: 0.0 }),
                "latin" => {
                    if let Some(f) = c.attr("typeface").and_then(|f| self.font(f)) {
                        rp.font = Some(f);
                    }
                }
                _ => {}
            }
        }
    }

    /// A paragraph properties element (`a:pPr`, `a:lvl1pPr`…) over `pp`.
    fn para_props(&self, pp: &mut Pp, n: &Node) {
        if let Some(v) = n.attr("algn").filter(|v| ["l", "ctr", "r", "just", "dist", "justLow", "thaiDist"].contains(v)) {
            pp.algn = if v.starts_with("just") || v == "dist" || v == "thaiDist" { "just".into() } else { v.into() };
        }
        if let Some(v) = attr_num(n, "marL").filter(|v| v.abs() < 51_206_400.0) {
            pp.mar_l = v;
        }
        if let Some(v) = attr_num(n, "indent").filter(|v| v.abs() < 51_206_400.0) {
            pp.indent = v;
        }
        for c in &n.children {
            match c.local() {
                "lnSpc" => pp.ln = spacing(c),
                "spcBef" => pp.bef = spacing(c),
                "spcAft" => pp.aft = spacing(c),
                "buNone" => pp.bu = Bu::None,
                "buChar" => pp.bu = Bu::Char(c.attr("char").unwrap_or("•").to_string()),
                "buAutoNum" => pp.bu = Bu::Num(c.attr("type").filter(|t| t.len() < 24 && t.chars().all(|ch| ch.is_ascii_alphabetic())).unwrap_or("arabicPeriod").to_string(), attr_num(c, "startAt").map(|v| v as i64).unwrap_or(1)),
                "buFont" => pp.bu_font = c.attr("typeface").map(str::to_string),
                "buFontTx" => pp.bu_font = None,
                "buClr" => pp.bu_color = self.colors().first(c),
                "buClrTx" => pp.bu_color = None,
                "buSzPct" => pp.bu_size = attr_num(c, "val").map(|v| v / 100_000.0),
                "buSzTx" => pp.bu_size = None,
                "defRPr" => self.run_props(&mut pp.rp, c),
                _ => {}
            }
        }
    }

    /// The placeholder on the layout and the master a slide placeholder inherits from.
    fn inherit<'b>(&'b self, phn: &Node) -> (Option<&'b Node>, Option<&'b Node>) {
        let kind = phn.attr("type").unwrap_or("obj");
        let idx = phn.attr("idx");
        let layout = tree(&self.layout.x.root).and_then(|t| find_ph(t, Some(kind), idx));
        let lkind = layout.and_then(ph).and_then(|p| p.attr("type")).unwrap_or(kind);
        let master = tree(&self.master.x.root).and_then(|t| find_ph(t, Some(master_type(lkind)), None));
        (layout, master)
    }

    /// The master's text style a placeholder type uses.
    fn txstyle(&self, kind: Option<&str>) -> Option<&Node> {
        let st = self.master.x.root.child("txStyles")?;
        match kind {
            Some("title" | "ctrTitle") => st.child("titleStyle"),
            Some("dt" | "ftr" | "sldNum" | "hdr") => st.child("otherStyle"),
            Some(_) => st.child("bodyStyle"),
            None => st.child("otherStyle"),
        }
    }

    fn fill(&self, owner: Owner, n: &Node) -> Option<String> {
        let c = self.colors();
        match n.local() {
            "noFill" => Some("null".into()),
            "solidFill" => c.first(n).map(|col| format!(r#"{{"t":"solid",{}"#, &color_json(&col)[1..])),
            "gradFill" => {
                let mut stops: Vec<(f64, Rgba)> = n.child("gsLst").map(|l| l.children.iter().filter_map(|gs| Some((attr_num(gs, "pos").unwrap_or(0.0).clamp(0.0, 100_000.0) / 1000.0, c.first(gs)?))).collect()).unwrap_or_default();
                stops.sort_by(|a, b| a.0.total_cmp(&b.0));
                if stops.is_empty() {
                    return None;
                }
                let ang = n.child("lin").and_then(|l| attr_num(l, "ang")).unwrap_or(5_400_000.0) / 60_000.0;
                let radial = n.child("path").is_some();
                let list: Vec<String> = stops.iter().map(|(p, col)| format!("[{},{}]", num(*p), color_json(col))).collect();
                Some(format!(r#"{{"t":"grad","ang":{},"radial":{},"stops":[{}]}}"#, num(ang), radial, list.join(",")))
            }
            "pattFill" => n.child("fgClr").and_then(|f| c.first(f)).map(|col| format!(r#"{{"t":"solid",{}"#, &color_json(&col)[1..])),
            "blipFill" => {
                let blip = n.child("blip")?;
                let id = blip.attrs.iter().find(|(k, _)| crate::xml::local(k) == "embed").map(|(_, v)| v.as_str())?;
                let mut w = W::new();
                w.s("t", "img").s("key", &image_key(owner, id));
                Some(w.end())
            }
            _ => None,
        }
    }

    /// A style reference's colour (`a:fillRef`, `a:lnRef`, `a:fontRef`), unless its index is 0.
    fn style_ref(&self, shape: &Node, which: &str) -> Option<(f64, Rgba)> {
        let r = shape.child("style")?.child(which)?;
        let idx = attr_num(r, "idx").unwrap_or(0.0);
        let col = self.colors().first(r)?;
        Some((idx, col))
    }

    fn background(&self, slide: Option<(Owner, &Node)>) -> String {
        let layers: Vec<(Owner, &Node)> = slide
            .into_iter()
            .chain([(Owner { key: &self.layout.x.path, src: &self.layout.x.src, rels: &self.layout.x.rels }, &self.layout.x.root), (Owner { key: &self.master.x.path, src: &self.master.x.src, rels: &self.master.x.rels }, &self.master.x.root)])
            .collect();
        for (owner, root) in layers {
            let Some(bg) = root.child("cSld").and_then(|c| c.child("bg")) else { continue };
            if let Some(pr) = bg.child("bgPr") {
                if let Some(f) = pr.children.iter().find_map(|c| self.fill(owner, c)) {
                    return f;
                }
            }
            if let Some(r) = bg.child("bgRef") {
                if let Some(col) = self.colors().first(r) {
                    return format!(r#"{{"t":"solid",{}"#, &color_json(&col)[1..]);
                }
            }
        }
        r#"{"t":"solid","c":"FFFFFF"}"#.into()
    }
}

fn master_type(kind: &str) -> &str {
    match kind {
        "ctrTitle" | "title" => "title",
        "dt" | "ftr" | "sldNum" | "hdr" => kind,
        _ => "body",
    }
}

fn find_ph<'a>(tree: &'a Node, kind: Option<&str>, idx: Option<&str>) -> Option<&'a Node> {
    let phs: Vec<(&Node, &Node)> = items(tree).into_iter().filter_map(|s| ph(s).map(|p| (s, p))).collect();
    if let Some(idx) = idx {
        if let Some((s, _)) = phs.iter().find(|(_, p)| p.attr("idx") == Some(idx)) {
            return Some(s);
        }
    }
    let kind = kind?;
    let same = |a: &str, b: &str| a == b || (master_type(a) == "title" && master_type(b) == "title");
    phs.iter().find(|(_, p)| same(p.attr("type").unwrap_or("obj"), kind)).map(|(s, _)| *s)
}

fn image_key(owner: Owner, rid: &str) -> String {
    format!("{}#{}", owner.key, rid)
}

const DASHES: &[&str] = &["solid", "dot", "dash", "lgDash", "dashDot", "lgDashDot", "lgDashDotDot", "sysDash", "sysDot", "sysDashDot", "sysDashDotDot"];
const ENDS: &[&str] = &["triangle", "stealth", "diamond", "oval", "arrow"];

fn ok_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_ascii_alphanumeric())
}

/// A custom geometry's paths as numeric commands.
fn cust_geom(g: &Node) -> String {
    let mut guides: HashMap<String, f64> = HashMap::new();
    for list in ["avLst", "gdLst"] {
        for gd in g.child(list).map(|l| l.children.as_slice()).unwrap_or_default() {
            if let (Some(n), Some(f)) = (gd.attr("name"), gd.attr("fmla")) {
                if let Some(v) = f.strip_prefix("val ").and_then(|v| v.trim().parse::<f64>().ok()) {
                    guides.insert(n.to_string(), v);
                }
            }
        }
    }
    let val = |v: Option<&str>| -> f64 { v.map(|v| v.parse::<f64>().ok().or_else(|| guides.get(v).copied()).unwrap_or(0.0)).filter(|v| v.is_finite()).unwrap_or(0.0) };
    let pt = |n: &Node| format!("{},{}", num(val(n.attr("x"))), num(val(n.attr("y"))));
    let mut paths = Vec::new();
    for p in g.child("pathLst").map(|l| l.children.as_slice()).unwrap_or_default() {
        let mut cmds = Vec::new();
        for c in &p.children {
            let pts: Vec<String> = c.children.iter().filter(|x| x.is("pt")).map(pt).collect();
            let cmd = match (c.local(), pts.len()) {
                ("moveTo", 1) => format!(r#"["M",{}]"#, pts[0]),
                ("lnTo", 1) => format!(r#"["L",{}]"#, pts[0]),
                ("cubicBezTo", 3) => format!(r#"["C",{}]"#, pts.join(",")),
                ("quadBezTo", 2) => format!(r#"["Q",{}]"#, pts.join(",")),
                ("arcTo", _) => format!(r#"["A",{},{},{},{}]"#, num(val(c.attr("wR"))), num(val(c.attr("hR"))), num(val(c.attr("stAng"))), num(val(c.attr("swAng")))),
                ("close", _) => r#"["Z"]"#.to_string(),
                _ => continue,
            };
            cmds.push(cmd);
        }
        let mut w = W::new();
        w.n("w", attr_num(p, "w").unwrap_or(0.0)).n("h", attr_num(p, "h").unwrap_or(0.0)).b("fill", p.attr("fill") != Some("none")).b("stroke", p.attr("stroke") != Some("0") && p.attr("stroke") != Some("false")).raw("cmds", &format!("[{}]", cmds.join(",")));
        paths.push(w.end());
    }
    format!(r#"{{"paths":[{}]}}"#, paths.join(","))
}

fn prst_geom(g: &Node) -> String {
    let name = g.attr("prst").filter(|p| ok_name(p)).unwrap_or("rect");
    let mut av = W::new();
    for gd in g.child("avLst").map(|l| l.children.as_slice()).unwrap_or_default() {
        if let (Some(n), Some(v)) = (gd.attr("name").filter(|n| ok_name(n)), gd.attr("fmla").and_then(|f| f.strip_prefix("val ")).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite())) {
            av.n(n, v);
        }
    }
    let mut w = W::new();
    w.s("prst", name).raw("av", &av.end());
    w.end()
}

/// How a shape on a slide is shown: whether it's the slide's own (and can
/// be edited) or part of the layout and master behind it.
#[derive(Clone, Copy, PartialEq)]
enum Layer {
    Slide,
    Behind,
}

impl Ctx<'_> {
    #[allow(clippy::too_many_arguments)]
    fn shape(&self, owner: Owner, n: &Node, tf: Tf, layer: Layer, index: Option<usize>, out: &mut Vec<String>, depth: usize) {
        if depth > 32 {
            return;
        }
        if shape_hidden(n) {
            return;
        }
        let src = owner.src;
        let phn = if layer == Layer::Slide { ph(n) } else { None };
        // On layouts and masters, placeholders are templates, not content.
        if layer == Layer::Behind && ph(n).is_some() {
            return;
        }
        let (lay, mas) = phn.map(|p| self.inherit(p)).unwrap_or((None, None));
        let xf = xfrm(n).or_else(|| lay.and_then(xfrm)).or_else(|| mas.and_then(xfrm));
        let mut w = W::new();
        if let Some(i) = index {
            w.n("i", i as f64);
        }
        let kind = match n.local() {
            "sp" => "sp",
            "pic" => "pic",
            "grpSp" => "grp",
            "cxnSp" => "cxn",
            "graphicFrame" => "frame",
            _ => "other",
        };
        if let Some(c) = crate::shape::cnvpr(n) {
            w.s("name", c.attr("name").unwrap_or(""));
        }
        if let Some(x) = &xf {
            let (x0, y0) = (tf.sx * x.x + tf.tx, tf.sy * x.y + tf.ty);
            w.n("x", x0).n("y", y0).n("w", tf.sx * x.w).n("h", tf.sy * x.h);
            if x.rot != 0.0 && x.rot.is_finite() {
                w.n("rot", x.rot);
            }
            if x.fh {
                w.b("fh", true);
            }
            if x.fv {
                w.b("fv", true);
            }
        }
        match n.local() {
            "grpSp" => {
                w.s("kind", "grp");
                let Some(g) = n.child("grpSpPr").and_then(|p| p.child("xfrm")).map(read_xfrm) else { return };
                let inner = tf.group(&g);
                let mut kids = Vec::new();
                for c in items(n) {
                    self.shape(owner, c, inner, layer, None, &mut kids, depth + 1);
                }
                w.raw("kids", &format!("[{}]", kids.join(",")));
            }
            "AlternateContent" => {
                // Newer content (some charts, ink, equations) carries a fallback
                // picture for software that doesn't know it: show that.
                let alt = n.child("Fallback").or_else(|| n.child("Choice"));
                let mut kids = Vec::new();
                for c in alt.map(|a| a.children.as_slice()).unwrap_or_default() {
                    self.shape(owner, c, tf, layer, None, &mut kids, depth + 1);
                }
                w.s("kind", "alt").raw("kids", &format!("[{}]", kids.join(",")));
            }
            "graphicFrame" => {
                let data = n.find("graphicData");
                let uri = data.and_then(|d| d.attr("uri")).unwrap_or("");
                if uri.ends_with("/table") {
                    w.s("kind", "tbl");
                    if let Some(t) = data.and_then(|d| d.child("tbl")) {
                        w.raw("tbl", &self.table(owner, t));
                    }
                } else if uri.ends_with("/diagram") {
                    w.s("kind", "frame").s("what", "diagram");
                    if let Some(kids) = self.diagram(owner, n, tf, depth) {
                        w.raw("kids", &kids);
                    }
                } else {
                    w.s("kind", "frame").s("what", if uri.ends_with("/chart") { "chart" } else { "object" });
                }
            }
            _ => {
                w.s("kind", kind);
                // Geometry.
                let sppr = n.child("spPr");
                let geom = sppr.and_then(|s| s.child("custGeom")).map(cust_geom).or_else(|| sppr.and_then(|s| s.child("prstGeom")).map(prst_geom)).or_else(|| [lay, mas].into_iter().flatten().filter_map(|s| s.child("spPr")?.child("prstGeom")).next().map(prst_geom));
                w.raw("geom", &geom.unwrap_or_else(|| r#"{"prst":"rect","av":{}}"#.into()));
                // Fill.
                let own_fill = |s: &Node, o: Owner| s.child("spPr").and_then(|p| p.children.iter().find(|c| crate::shape::FILLS.contains(&c.local()) && c.local() != "grpFill").and_then(|c| self.fill(o, c)));
                let lo = Owner { key: &self.layout.x.path, src: &self.layout.x.src, rels: &self.layout.x.rels };
                let mo = Owner { key: &self.master.x.path, src: &self.master.x.src, rels: &self.master.x.rels };
                let mut fill = own_fill(n, owner).or_else(|| lay.and_then(|l| own_fill(l, lo))).or_else(|| mas.and_then(|m| own_fill(m, mo)));
                if fill.is_none() && n.local() != "pic" {
                    fill = self.style_ref(n, "fillRef").map(|(idx, c)| if idx == 0.0 { "null".into() } else { format!(r#"{{"t":"solid",{}"#, &color_json(&c)[1..]) });
                }
                if let Some(f) = fill {
                    w.raw("fill", &f);
                }
                if let Some(l) = self.line(n, lay, mas) {
                    w.raw("line", &l);
                }
                if n.local() == "pic" {
                    if let Some(bf) = n.child("blipFill") {
                        if let Some(id) = bf.child("blip").and_then(|b| b.attrs.iter().find(|(k, _)| crate::xml::local(k) == "embed").map(|(_, v)| v.as_str())) {
                            w.s("img", &image_key(owner, id));
                        }
                        if let Some(r) = bf.child("srcRect") {
                            let v = |k: &str| attr_num(r, k).unwrap_or(0.0).clamp(-100_000.0, 100_000.0) / 1000.0;
                            w.raw("crop", &format!("[{},{},{},{}]", num(v("l")), num(v("t")), num(v("r")), num(v("b"))));
                        }
                    }
                }
                if let Some(tb) = n.child("txBody") {
                    w.raw("text", &self.text(src, n, tb, phn, lay, mas));
                }
                if let Some(p) = phn {
                    w.s("ph", p.attr("type").filter(|t| ok_name(t)).unwrap_or("obj"));
                }
                if n.child("nvSpPr").and_then(|nv| nv.child("cNvSpPr")).is_some_and(|s| s.attr("txBox") == Some("1")) {
                    w.b("txbox", true);
                }
            }
        }
        out.push(w.end());
    }

    fn line(&self, n: &Node, lay: Option<&Node>, mas: Option<&Node>) -> Option<String> {
        let own = |s: &Node| s.child("spPr").and_then(|p| p.child("ln")).cloned();
        let ln = own(n).or_else(|| lay.and_then(own)).or_else(|| mas.and_then(own));
        let style = self.style_ref(n, "lnRef");
        let (color, width) = match &ln {
            Some(l) if l.child("noFill").is_some() => return Some("null".into()),
            Some(l) => {
                let c = l.child("solidFill").and_then(|f| self.colors().first(f)).or_else(|| l.child("gradFill").and_then(|g| g.find("gs")).and_then(|gs| self.colors().first(gs))).or_else(|| style.clone().filter(|s| s.0 > 0.0).map(|s| s.1));
                let w = attr_num(l, "w").or_else(|| style.as_ref().map(|s| self.master.theme.ln_w.get((s.0 as usize).saturating_sub(1)).copied().unwrap_or(12_700.0))).unwrap_or(9525.0);
                (c?, w)
            }
            None => {
                let (idx, c) = style.filter(|s| s.0 > 0.0)?;
                (c, self.master.theme.ln_w.get(idx as usize - 1).copied().unwrap_or(12_700.0))
            }
        };
        let mut w = W::new();
        w.s("c", &color.hex).n("w", width.clamp(0.0, 1_270_000.0));
        if color.a < 1.0 {
            w.n("a", color.a);
        }
        if let Some(d) = ln.as_ref().and_then(|l| l.child("prstDash")).and_then(|d| d.attr("val")).filter(|d| DASHES.contains(d)) {
            w.s("dash", d);
        }
        for (k, e) in [("head", "headEnd"), ("tail", "tailEnd")] {
            if let Some(t) = ln.as_ref().and_then(|l| l.child(e)).and_then(|h| h.attr("type")).filter(|t| ENDS.contains(t)) {
                w.s(k, t);
            }
        }
        Some(w.end())
    }

    /// A text body with every paragraph and run resolved.
    #[allow(clippy::too_many_arguments)]
    fn text(&self, src: &str, shape: &Node, tb: &Node, phn: Option<&Node>, lay: Option<&Node>, mas: Option<&Node>) -> String {
        let lst = |s: Option<&Node>| s.and_then(|s| s.child("txBody")).and_then(|t| t.child("lstStyle")).cloned();
        let kind = phn.map(|p| p.attr("type").unwrap_or("obj")).or_else(|| lay.and_then(ph).map(|p| p.attr("type").unwrap_or("obj")));
        let mut layers: Vec<Node> = Vec::new();
        if let Some(d) = self.p.pres.root.child("defaultTextStyle") {
            layers.push(d.clone());
        }
        if phn.is_some() {
            if let Some(s) = self.txstyle(kind) {
                layers.push(s.clone());
            }
        } else if let Some(s) = self.txstyle(None) {
            layers.push(s.clone());
        }
        layers.extend(lst(mas));
        layers.extend(lst(lay));
        let font_ref = shape.child("style").and_then(|s| s.child("fontRef"));
        let font_ref_color = font_ref.and_then(|r| self.colors().first(r));
        let font_ref_face = font_ref.and_then(|r| r.attr("idx")).map(|i| if i == "major" { "+mj-lt" } else { "+mn-lt" });
        let own_lst = tb.child("lstStyle").cloned();
        self.body_json(src, tb, &layers, own_lst.as_ref(), font_ref_color, font_ref_face, [mas, lay], phn, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn body_json(&self, src: &str, tb: &Node, layers: &[Node], own_lst: Option<&Node>, ref_color: Option<Rgba>, ref_face: Option<&str>, inherit: [Option<&Node>; 2], phn: Option<&Node>, cell: Option<Cell>) -> String {
        // Body properties: master, then layout, then the shape's own.
        let mut anchor = "t".to_string();
        let mut ins = [91_440.0, 45_720.0, 91_440.0, 45_720.0];
        let mut wrap = true;
        let mut scale = 1.0;
        let mut ln_red = 0.0;
        let mut vert = String::from("horz");
        let mut autofit = false;
        let bps = inherit.iter().filter_map(|s| s.and_then(|s| s.child("txBody")).and_then(|t| t.child("bodyPr"))).chain(tb.child("bodyPr"));
        for bp in bps {
            if let Some(a) = bp.attr("anchor").filter(|a| ["t", "ctr", "b", "just", "dist"].contains(a)) {
                anchor = if a == "t" || a == "ctr" || a == "b" { a.into() } else { "ctr".into() };
            }
            for (k, key) in ["lIns", "tIns", "rIns", "bIns"].iter().enumerate() {
                if let Some(v) = attr_num(bp, key).filter(|v| (0.0..5_000_000.0).contains(v)) {
                    ins[k] = v;
                }
            }
            if let Some(v) = bp.attr("wrap") {
                wrap = v != "none";
            }
            if let Some(v) = bp.attr("vert").filter(|v| ok_name(v)) {
                vert = v.to_string();
            }
            if let Some(f) = bp.child("normAutofit") {
                scale = attr_num(f, "fontScale").map(|v| (v / 100_000.0).clamp(0.05, 1.0)).unwrap_or(1.0);
                ln_red = attr_num(f, "lnSpcReduction").map(|v| (v / 100_000.0).clamp(0.0, 0.9)).unwrap_or(0.0);
            }
            if bp.child("spAutoFit").is_some() {
                autofit = true;
            }
            if bp.child("noAutofit").is_some() {
                scale = 1.0;
                ln_red = 0.0;
            }
        }
        if let Some(Cell(pr)) = cell {
            // A table cell's margins and anchor are on its tcPr, not its bodyPr.
            let m = |k: &str, d: f64| pr.and_then(|p| attr_num(p, k)).filter(|v| (0.0..5_000_000.0).contains(v)).unwrap_or(d);
            ins = [m("marL", 91_440.0), m("marT", 45_720.0), m("marR", 91_440.0), m("marB", 45_720.0)];
            anchor = pr.and_then(|p| p.attr("anchor")).filter(|a| ["t", "ctr", "b"].contains(a)).unwrap_or("t").to_string();
            wrap = true;
        }
        let body = Body::read(src, tb);
        let mut counters: [i64; 9] = [0; 9];
        let mut paras = Vec::new();
        let mut empty = true;
        for (pi, p) in body.paras.iter().enumerate() {
            let pnode = tb.children.iter().filter(|c| c.is("p")).nth(pi);
            let ppr = pnode.and_then(|n| n.child("pPr"));
            let lvl = ppr.and_then(|n| attr_num(n, "lvl")).map(|v| v.clamp(0.0, 8.0) as usize).unwrap_or(0);
            let lname = format!("lvl{}pPr", lvl + 1);
            let mut pp = Pp::default();
            for (k, l) in layers.iter().enumerate() {
                // The presentation's default style is the base; then master and layout.
                if let Some(d) = l.child("defPPr").filter(|_| k == 0) {
                    self.para_props(&mut pp, d);
                }
                if let Some(n) = l.child(&lname) {
                    self.para_props(&mut pp, n);
                }
            }
            if let Some(c) = &ref_color {
                pp.rp.color = Some(c.clone());
            }
            if let Some(f) = ref_face.and_then(|f| self.font(f)) {
                pp.rp.font = Some(f);
            }
            if let Some(n) = own_lst.and_then(|l| l.child(&lname)) {
                self.para_props(&mut pp, n);
            }
            if let Some(n) = ppr {
                self.para_props(&mut pp, n);
            }
            // Numbering: counts consecutive numbered paragraphs at each level.
            for c in counters.iter_mut().skip(lvl + 1) {
                *c = 0;
            }
            let has_text = !p.items.is_empty();
            if has_text {
                empty = false;
            }
            let bullet = match &pp.bu {
                Bu::Num(scheme, start) if has_text => {
                    counters[lvl] += 1;
                    Some(number_label(scheme, start + counters[lvl] - 1))
                }
                Bu::Char(c) if has_text => {
                    counters[lvl] = 0;
                    Some(bullet_char(c, pp.bu_font.as_deref()))
                }
                _ => {
                    if has_text {
                        counters[lvl] = 0;
                    }
                    None
                }
            };
            let mut runs = Vec::new();
            // The paragraph's items in the XML, in the order Body read them.
            let rnodes: Vec<&Node> = pnode.map(|n| n.children.iter().filter(|c| !matches!(c.local(), "pPr" | "endParaRPr")).collect()).unwrap_or_default();
            for (ii, item) in p.items.iter().enumerate() {
                let mut rp = pp.rp.clone();
                if let Some(r) = rnodes.get(ii).and_then(|n| n.child("rPr")) {
                    self.run_props(&mut rp, r);
                }
                let (k, t) = match item {
                    Item::Run { text, .. } => ("r", text.as_str()),
                    Item::Br { .. } => ("br", ""),
                    Item::Fld { text, .. } => ("fld", text.as_str()),
                    Item::Other { .. } => ("x", ""),
                };
                runs.push(run_json(k, t, &rp, scale));
            }
            let mut end_rp = pp.rp.clone();
            if let Some(e) = pnode.and_then(|n| n.child("endParaRPr")) {
                self.run_props(&mut end_rp, e);
            }
            let mut w = W::new();
            w.s("algn", &pp.algn).n("marL", pp.mar_l).n("ind", pp.indent).n("lvl", lvl as f64);
            let sp = |w: &mut W, k: &str, v: Option<(bool, f64)>, red: f64| {
                if let Some((pct, v)) = v {
                    w.raw(k, &format!(r#"{{"{}":{}}}"#, if pct { "pct" } else { "pt" }, num(if pct { (v * (1.0 - red)).clamp(0.0, 10.0) } else { (v * scale).clamp(0.0, 2000.0) })));
                }
            };
            sp(&mut w, "lnSpc", pp.ln.or(if ln_red > 0.0 { Some((true, 1.0)) } else { None }), ln_red);
            sp(&mut w, "spcBef", pp.bef, 0.0);
            sp(&mut w, "spcAft", pp.aft, 0.0);
            if let Some(b) = bullet {
                let mut bw = W::new();
                bw.s("t", &b);
                if let Some(c) = pp.bu_color.as_ref().or(pp.rp.color.as_ref()) {
                    bw.s("c", &c.hex);
                }
                bw.n("size", pp.bu_size.unwrap_or(1.0).clamp(0.25, 4.0));
                if let Some(f) = pp.bu_font.as_deref().filter(|f| crate::text::font_ok(f) && !f.contains("Wingdings") && *f != "Symbol") {
                    bw.s("font", f);
                }
                w.raw("bu", &bw.end());
            }
            w.raw("runs", &format!("[{}]", runs.join(",")));
            w.raw("end", &run_json("r", "", &end_rp, scale));
            paras.push(w.end());
        }
        let mut w = W::new();
        w.s("anchor", &anchor).raw("ins", &format!("[{},{},{},{}]", num(ins[0]), num(ins[1]), num(ins[2]), num(ins[3]))).b("wrap", wrap).s("vert", &vert).b("autofit", autofit);
        if empty {
            if let Some(p) = phn {
                let custom = inherit[1].and_then(ph).is_some_and(|lp| lp.attr("hasCustomPrompt") == Some("1"));
                let prompt = if custom {
                    inherit[1].and_then(|l| l.child("txBody")).map(|t| Body::read(&self.layout.x.src, t).plain()).unwrap_or_default()
                } else {
                    match p.attr("type").unwrap_or("obj") {
                        "title" | "ctrTitle" => "Click to add title",
                        "subTitle" => "Click to add subtitle",
                        "dt" | "ftr" | "sldNum" | "hdr" => "",
                        _ => "Click to add text",
                    }
                    .to_string()
                };
                w.s("prompt", &prompt);
            }
        }
        w.raw("paras", &format!("[{}]", paras.join(",")));
        w.end()
    }

    fn table(&self, owner: Owner, t: &Node) -> String {
        let src = owner.src;
        let cols: Vec<String> = t.child("tblGrid").map(|g| g.children.iter().map(|c| num(attr_num(c, "w").unwrap_or(0.0).max(0.0))).collect()).unwrap_or_default();
        let tpr = t.child("tblPr");
        let flag = |k: &str| tpr.and_then(|p| attr_bool(p, k)).unwrap_or(false);
        let style_id = tpr.and_then(|p| p.child("tableStyleId")).map(|s| s.text(src).trim().to_string());
        let ts = self.p.table_styles.as_ref();
        let st = ts.and_then(|x| x.root.children.iter().find(|s| s.is("tblStyle") && s.attr("styleId").map(str::trim) == style_id.as_deref()));
        let rows: Vec<&Node> = t.children.iter().filter(|c| c.is("tr")).collect();
        let nrows = rows.len();
        let mut layers: Vec<Node> = Vec::new();
        if let Some(d) = self.p.pres.root.child("defaultTextStyle") {
            layers.push(d.clone());
        }
        if let Some(s) = self.txstyle(None) {
            layers.push(s.clone());
        }
        let mut out_rows = Vec::new();
        for (ri, r) in rows.iter().enumerate() {
            let mut cells = Vec::new();
            let ncols = r.children.iter().filter(|c| c.is("tc")).count();
            for (ci, c) in r.children.iter().filter(|c| c.is("tc")).enumerate() {
                // The table style's parts that apply to this cell, weakest first.
                let mut parts = vec!["wholeTbl"];
                if flag("bandRow") {
                    // Banding counts from the first row under a header row.
                    let header = flag("firstRow");
                    if !(header && ri == 0) && (ri - usize::from(header)) % 2 == 0 {
                        parts.push("band1H");
                    }
                }
                if flag("bandCol") && ci % 2 == usize::from(flag("firstCol")) % 2 {
                    parts.push("band1V");
                }
                if flag("lastCol") && ci + 1 == ncols {
                    parts.push("lastCol");
                }
                if flag("firstCol") && ci == 0 {
                    parts.push("firstCol");
                }
                if flag("lastRow") && ri + 1 == nrows {
                    parts.push("lastRow");
                }
                if flag("firstRow") && ri == 0 {
                    parts.push("firstRow");
                }
                let mut fill: Option<String> = None;
                let mut txt_color: Option<Rgba> = None;
                let mut bold = None;
                let mut borders: [Option<String>; 4] = [None, None, None, None];
                for part in &parts {
                    let Some(p) = st.and_then(|s| s.child(part)) else { continue };
                    if let Some(tc) = p.child("tcStyle") {
                        if let Some(f) = tc.child("fill") {
                            if let Some(x) = f.children.iter().find_map(|c| self.fill(owner, c)) {
                                fill = Some(x);
                            }
                        }
                        if let Some(f) = tc.child("fillRef").and_then(|r| self.colors().first(r)) {
                            fill = Some(format!(r#"{{"t":"solid",{}"#, &color_json(&f)[1..]));
                        }
                        if let Some(b) = tc.child("tcBdr") {
                            let edge = |names: &[&str]| names.iter().find_map(|n| b.child(n)).and_then(|e| self.border(e.child("ln")?));
                            let top = if ri == 0 { edge(&["top"]) } else { edge(&["insideH", "top"]) };
                            let bottom = if ri + 1 == nrows { edge(&["bottom"]) } else { edge(&["insideH", "bottom"]) };
                            let left = if ci == 0 { edge(&["left"]) } else { edge(&["insideV", "left"]) };
                            let right = if ci + 1 == ncols { edge(&["right"]) } else { edge(&["insideV", "right"]) };
                            for (k, v) in [left, top, right, bottom].into_iter().enumerate() {
                                if v.is_some() {
                                    borders[k] = v;
                                }
                            }
                        }
                    }
                    if let Some(tx) = p.child("tcTxStyle") {
                        if let Some(b) = tx.attr("b") {
                            bold = Some(b == "on");
                        }
                        if let Some(col) = self.colors().first(tx).or_else(|| tx.child("fontRef").and_then(|r| self.colors().first(r))) {
                            txt_color = Some(col);
                        }
                    }
                }
                let tcpr = c.child("tcPr");
                if let Some(pr) = tcpr {
                    if let Some(f) = pr.children.iter().find(|c| crate::shape::FILLS.contains(&c.local())).and_then(|f| self.fill(owner, f)) {
                        fill = Some(f);
                    }
                    for (k, e) in ["lnL", "lnT", "lnR", "lnB"].iter().enumerate() {
                        if let Some(l) = pr.child(e) {
                            borders[k] = self.border(l).or(Some("null".into()));
                        }
                    }
                }
                let mut w = W::new();
                w.n("r", ri as f64).n("c", ci as f64);
                for (k, a) in ["gridSpan", "rowSpan"].iter().enumerate() {
                    if let Some(v) = attr_num(c, a).filter(|v| *v > 1.0 && *v < 1000.0) {
                        w.n(["cs", "rs"][k], v);
                    }
                }
                if attr_bool(c, "hMerge") == Some(true) || attr_bool(c, "vMerge") == Some(true) {
                    w.b("merged", true);
                }
                if let Some(f) = fill {
                    w.raw("fill", &f);
                }
                w.raw("bdr", &format!("[{}]", borders.iter().map(|b| b.clone().unwrap_or_else(|| "null".into())).collect::<Vec<_>>().join(",")));
                let mut cell_layers = layers.clone();
                let mut style_rpr = String::from("<a:lvl1pPr><a:defRPr");
                if let Some(b) = bold {
                    style_rpr.push_str(if b { r#" b="1""# } else { r#" b="0""# });
                }
                style_rpr.push_str("/></a:lvl1pPr>");
                if let Ok(n) = parse(&format!("<a:lst>{style_rpr}</a:lst>")) {
                    cell_layers.push(n);
                }
                if let Some(tb) = c.child("txBody") {
                    let cell = Cell(tcpr);
                    w.raw("text", &self.body_json(src, tb, &cell_layers, tb.child("lstStyle"), txt_color.clone(), None, [None, None], None, Some(cell)));
                }
                cells.push(w.end());
            }
            let mut rw = W::new();
            rw.n("h", attr_num(r, "h").unwrap_or(370_840.0).max(0.0)).raw("cells", &format!("[{}]", cells.join(",")));
            out_rows.push(rw.end());
        }
        format!(r#"{{"cols":[{}],"rows":[{}]}}"#, cols.join(","), out_rows.join(","))
    }

    fn border(&self, ln: &Node) -> Option<String> {
        if ln.child("noFill").is_some() {
            return Some("null".into());
        }
        let c = ln.child("solidFill").and_then(|f| self.colors().first(f))?;
        let mut w = W::new();
        w.s("c", &c.hex).n("w", attr_num(ln, "w").unwrap_or(12_700.0).clamp(0.0, 1_270_000.0));
        Some(w.end())
    }

    /// SmartArt: the drawing presentation software saved alongside the diagram.
    fn diagram(&self, owner: Owner, frame: &Node, tf: Tf, depth: usize) -> Option<String> {
        let ids = frame.find("relIds")?;
        let dm = rid_named(ids, "dm")?;
        let dm_part = owner.rel(dm)?.target.clone();
        let drawing_rid = self.p.diagram_drawings.get(&dm_part)?;
        let drawing = self.p.extra.get(&owner.rel(drawing_rid)?.target)?;
        let t = drawing.root.find("spTree")?;
        let off = xfrm(frame)?;
        let inner = Tf { sx: tf.sx, sy: tf.sy, tx: tf.sx * off.x + tf.tx, ty: tf.sy * off.y + tf.ty };
        let o = Owner { key: &drawing.path, src: &drawing.src, rels: &drawing.rels };
        let mut kids = Vec::new();
        for c in items(t) {
            self.shape(o, c, inner, Layer::Behind, None, &mut kids, depth + 1);
        }
        Some(format!("[{}]", kids.join(",")))
    }
}

/// A table cell's properties, which stand in for a body's.
#[derive(Clone, Copy)]
struct Cell<'a>(Option<&'a Node>);

fn rid_named<'a>(n: &'a Node, local: &str) -> Option<&'a str> {
    n.attrs.iter().find(|(k, _)| k.contains(':') && crate::xml::local(k) == local).map(|(_, v)| v.as_str())
}

fn shape_hidden(n: &Node) -> bool {
    crate::shape::cnvpr(n).is_some_and(|c| attr_bool(c, "hidden") == Some(true))
}

fn run_json(kind: &str, text: &str, rp: &Rp, scale: f64) -> String {
    let mut w = W::new();
    w.s("k", kind);
    if !text.is_empty() {
        w.s("t", text);
    }
    w.n("sz", (rp.sz * scale / 100.0).clamp(1.0, 4000.0));
    if rp.b {
        w.b("b", true);
    }
    if rp.i {
        w.b("i", true);
    }
    if rp.u {
        w.b("u", true);
    }
    if rp.s {
        w.b("s", true);
    }
    if rp.caps {
        w.b("caps", true);
    }
    if let Some(c) = &rp.color {
        w.s("c", &c.hex);
        if c.a < 1.0 {
            w.n("a", c.a);
        }
    }
    if let Some(f) = &rp.font {
        w.s("font", f);
    }
    if rp.baseline != 0.0 {
        w.n("base", rp.baseline);
    }
    w.end()
}

impl Pres {
    fn ctx(&self, slide: &Slide) -> Option<(Ctx<'_>, Node)> {
        let layout = self.layout(&slide.layout)?;
        let master = self.masters.get(layout.master)?;
        let root = parse(&slide.xml).ok()?;
        let over = |r: &Node| r.child("clrMapOvr").and_then(|o| o.child("overrideClrMapping")).map(ClrMap::read);
        let map = over(&root).or_else(|| over(&layout.x.root)).unwrap_or_else(|| master.map.clone());
        Some((Ctx { p: self, master, layout, map }, root))
    }

    /// One slide's view.
    pub fn slide_view(&self, slide: &Slide) -> String {
        let Some((ctx, root)) = self.ctx(slide) else { return r#"{"shapes":[],"behind":[],"bg":null}"#.into() };
        let owner = Owner { key: &slide.id, src: &slide.xml, rels: &slide.rels };
        let mut behind = Vec::new();
        let show = |r: &Node| r.attr("showMasterSp") != Some("0");
        if show(&root) {
            if show(&ctx.layout.x.root) {
                if let Some(t) = tree(&ctx.master.x.root) {
                    let o = Owner { key: &ctx.master.x.path, src: &ctx.master.x.src, rels: &ctx.master.x.rels };
                    for c in items(t) {
                        ctx.shape(o, c, ID, Layer::Behind, None, &mut behind, 0);
                    }
                }
            }
            if let Some(t) = tree(&ctx.layout.x.root) {
                let o = Owner { key: &ctx.layout.x.path, src: &ctx.layout.x.src, rels: &ctx.layout.x.rels };
                for c in items(t) {
                    ctx.shape(o, c, ID, Layer::Behind, None, &mut behind, 0);
                }
            }
        }
        let mut shapes = Vec::new();
        if let Some(t) = tree(&root) {
            for (i, c) in items(t).into_iter().enumerate() {
                let before = shapes.len();
                ctx.shape(owner, c, ID, Layer::Slide, Some(i), &mut shapes, 0);
                if shapes.len() == before {
                    // Hidden shapes keep their index, so the editor's indices match the file's.
                    shapes.push(format!(r#"{{"i":{i},"kind":"hidden"}}"#));
                }
            }
        }
        let mut w = W::new();
        w.raw("bg", &ctx.background(Some((owner, &root)))).raw("behind", &format!("[{}]", behind.join(","))).raw("shapes", &format!("[{}]", shapes.join(",")));
        w.s("notes", &Pres::notes_text(&slide.notes)).s("layout", &slide.layout).b("hidden", root.attr("show") == Some("0"));
        w.end()
    }

    /// The whole view: slide order and size, layouts, and the content of
    /// slides changed after `since` (all of them for 0).
    pub fn view(&self, since: u64) -> String {
        let mut w = W::new();
        w.n("rev", self.rev as f64).raw("size", &format!("[{},{}]", self.size.0, self.size.1));
        let order: Vec<String> = self.slides.iter().map(|s| format!(r#"{{"id":"{}","rev":{}}}"#, s.id, s.rev)).collect();
        w.raw("slides", &format!("[{}]", order.join(",")));
        let layouts: Vec<String> = self
            .layouts
            .iter()
            .map(|l| {
                let mut lw = W::new();
                lw.s("path", &l.x.path).s("name", &l.name).n("master", l.master as f64);
                lw.end()
            })
            .collect();
        w.raw("layouts", &format!("[{}]", layouts.join(",")));
        let mut data = W::new();
        for s in &self.slides {
            if s.rev > since {
                data.raw(&s.id, &self.slide_view(s));
            }
        }
        w.raw("data", &data.end());
        w.end()
    }

    /// A picture's bytes and MIME type, for a key from the view.
    pub fn image(&self, source: &[u8], key: &str) -> Option<(Vec<u8>, &'static str)> {
        let (owner, id) = key.rsplit_once('#')?;
        let rels: &[Rel] = if let Some(s) = self.slides.iter().find(|s| s.id == owner) {
            if let Some(m) = self.media.iter().find(|m| m.rid == id) {
                if !s.rels.iter().any(|r| r.id == id) {
                    let mime = crate::pres::IMAGE_TYPES.iter().find(|(e, _)| *e == m.ext)?.1;
                    return Some((m.bytes.clone(), mime));
                }
            }
            &s.rels
        } else if let Some(l) = self.layouts.iter().find(|l| l.x.path == owner) {
            &l.x.rels
        } else if let Some(m) = self.masters.iter().find(|m| m.x.path == owner) {
            &m.x.rels
        } else {
            &self.extra.get(owner)?.rels
        };
        let r = rels.iter().find(|r| r.id == id && !r.external)?;
        let ext = r.target.rsplit('.').next()?.to_ascii_lowercase();
        let mime = crate::pres::IMAGE_TYPES.iter().find(|(e, _)| *e == ext)?.1;
        let zip = crate::zip::Zip::open(source).ok()?;
        Some((zip.read(&r.target).ok()?, mime))
    }
}

