//! Text bodies (`p:txBody`, `a:txBody`): paragraphs of runs, line breaks and
//! fields, read from a shape's XML, edited, and written back.
//!
//! A paragraph nobody edited keeps the XML it was read from, so writing a
//! body back after a change to one paragraph rewrites that paragraph only.
//! Inside an edited paragraph, run properties (`a:rPr`), paragraph
//! properties (`a:pPr`) and anything this module doesn't interpret (math,
//! `mc:AlternateContent`) are kept as the XML they were.
//!
//! Positions are `(paragraph, offset)`, offsets in UTF-16 code units. A line
//! break counts as one unit (`\v`, as presentation software writes it in
//! plain text), as do fields and other items (`\u{FFFC}`).

use crate::el::{rename, set_attr, set_child};
use crate::json::Json;
use crate::xml::{esc, parse, splice, Node};

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Run { rpr: Option<String>, text: String },
    /// `a:br`, with its run properties inside.
    Br { xml: String },
    /// `a:fld` (slide number, date): shown, kept, not edited.
    Fld { xml: String, text: String },
    /// Anything else in a paragraph, kept as written.
    Other { xml: String },
}

impl Item {
    pub fn len(&self) -> usize {
        match self {
            Item::Run { text, .. } => text.encode_utf16().count(),
            _ => 1,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Para {
    /// The XML the paragraph was read from, until it's edited.
    pub orig: Option<String>,
    pub ppr: Option<String>,
    pub items: Vec<Item>,
    /// `a:endParaRPr`: the formatting of the paragraph mark (and of an empty line).
    pub end: Option<String>,
    /// The DrawingML prefix (`a`).
    pub a: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub paras: Vec<Para>,
    /// Where the paragraphs sit in the XML the body was read from.
    span: (usize, usize),
    a: String,
}

/// Run property children in schema order (CT_TextCharacterProperties).
pub const RPR_ORDER: &[&str] = &[
    "ln", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "effectLst", "effectDag", "highlight", "uLnTx", "uLn", "uFillTx", "uFill", "latin", "ea", "cs", "sym", "hlinkClick", "hlinkMouseOver", "rtl", "extLst",
];
pub const FILLS: &[&str] = &["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];

fn u16len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Split a string at a UTF-16 offset (clamped, and kept off the middle of a surrogate pair).
fn split16(s: &str, o: usize) -> (String, String) {
    let u: Vec<u16> = s.encode_utf16().collect();
    let mut o = o.min(u.len());
    if o > 0 && o < u.len() && (0xDC00..0xE000).contains(&u[o]) {
        o -= 1;
    }
    (String::from_utf16_lossy(&u[..o]), String::from_utf16_lossy(&u[o..]))
}

impl Para {
    pub fn read(src: &str, p: &Node) -> Para {
        let a = crate::xml::prefix(&p.name).to_string();
        let mut out = Para { orig: Some(p.xml(src).to_string()), ppr: None, items: Vec::new(), end: None, a };
        for c in &p.children {
            match c.local() {
                "pPr" => out.ppr = Some(c.xml(src).to_string()),
                "endParaRPr" => out.end = Some(c.xml(src).to_string()),
                "r" => out.items.push(Item::Run { rpr: c.child("rPr").map(|r| r.xml(src).to_string()), text: c.child("t").map(|t| t.text(src)).unwrap_or_default() }),
                "br" => out.items.push(Item::Br { xml: c.xml(src).to_string() }),
                "fld" => out.items.push(Item::Fld { xml: c.xml(src).to_string(), text: c.child("t").map(|t| t.text(src)).unwrap_or_default() }),
                _ => out.items.push(Item::Other { xml: c.xml(src).to_string() }),
            }
        }
        out
    }

    /// A new paragraph, optionally with text and run properties.
    pub fn new(a: &str, ppr: Option<String>, text: &str, rpr: Option<String>, end: Option<String>) -> Para {
        let items = if text.is_empty() { Vec::new() } else { vec![Item::Run { rpr, text: text.to_string() }] };
        Para { orig: None, ppr, items, end, a: a.to_string() }
    }

    pub fn len(&self) -> usize {
        self.items.iter().map(Item::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The paragraph's text; line breaks are `\v`, fields and other items `\u{FFFC}`.
    pub fn text(&self) -> String {
        self.items
            .iter()
            .map(|i| match i {
                Item::Run { text, .. } => text.clone(),
                Item::Br { .. } => "\u{b}".into(),
                _ => "\u{fffc}".into(),
            })
            .collect()
    }

    /// Text for reading aloud or notes: fields show their text.
    pub fn plain(&self) -> String {
        self.items
            .iter()
            .map(|i| match i {
                Item::Run { text, .. } | Item::Fld { text, .. } => text.clone(),
                Item::Br { .. } => "\u{b}".into(),
                Item::Other { .. } => String::new(),
            })
            .collect()
    }

    pub fn xml(&self) -> String {
        if let Some(o) = &self.orig {
            return o.clone();
        }
        let a = &self.a;
        let mut s = format!("<{a}:p>");
        if let Some(p) = &self.ppr {
            s.push_str(p);
        }
        for i in &self.items {
            match i {
                Item::Run { rpr, text } => {
                    s.push_str(&format!("<{a}:r>"));
                    if let Some(r) = rpr {
                        s.push_str(r);
                    }
                    s.push_str(&format!("<{a}:t>{}</{a}:t></{a}:r>", esc(text)));
                }
                Item::Br { xml } | Item::Fld { xml, .. } | Item::Other { xml } => s.push_str(xml),
            }
        }
        if let Some(e) = &self.end {
            s.push_str(e);
        }
        s.push_str(&format!("</{a}:p>"));
        s
    }

    fn touch(&mut self) {
        self.orig = None;
    }

    /// Make an item boundary at `o`, splitting a run if needed; returns the index of the item starting there.
    fn boundary(&mut self, o: usize) -> usize {
        let mut at = 0;
        for i in 0..self.items.len() {
            let n = self.items[i].len();
            if o == at {
                return i;
            }
            if o < at + n {
                if let Item::Run { rpr, text } = &self.items[i] {
                    let (l, r) = split16(text, o - at);
                    let rpr = rpr.clone();
                    self.items[i] = Item::Run { rpr: rpr.clone(), text: l };
                    self.items.insert(i + 1, Item::Run { rpr, text: r });
                    return i + 1;
                }
                return i + 1;
            }
            at += n;
        }
        self.items.len()
    }

    /// The run properties text typed at boundary `b` would get.
    fn rpr_at(&self, b: usize) -> Option<String> {
        let near = self.items[..b].iter().rev().chain(self.items[b..].iter());
        for i in near {
            match i {
                Item::Run { rpr, .. } => return rpr.clone(),
                Item::Br { xml } => {
                    let n = parse(xml).ok()?;
                    return n.child("rPr").map(|r| r.xml(xml).to_string());
                }
                _ => {}
            }
        }
        self.end.as_ref().and_then(|e| rename(e, "rPr").ok())
    }

    /// Insert text without paragraph breaks; `\v` becomes a line break.
    pub fn insert(&mut self, o: usize, text: &str) {
        self.touch();
        let mut o = o.min(self.len());
        for (k, seg) in text.split('\u{b}').enumerate() {
            if k > 0 {
                let b = self.boundary(o);
                let rpr = self.rpr_at(b).unwrap_or_default();
                self.items.insert(b, Item::Br { xml: format!("<{0}:br>{rpr}</{0}:br>", self.a) });
                o += 1;
            }
            if seg.is_empty() {
                continue;
            }
            let b = self.boundary(o);
            if b > 0 {
                if let Item::Run { text, .. } = &mut self.items[b - 1] {
                    text.push_str(seg);
                    o += u16len(seg);
                    continue;
                }
            }
            if let Some(Item::Run { text, .. }) = self.items.get_mut(b) {
                text.insert_str(0, seg);
            } else {
                let rpr = self.rpr_at(b);
                self.items.insert(b, Item::Run { rpr, text: seg.to_string() });
            }
            o += u16len(seg);
        }
        self.merge();
    }

    /// Delete `[from, to)`.
    pub fn delete(&mut self, from: usize, to: usize) {
        let (from, to) = (from.min(self.len()), to.min(self.len()));
        if from >= to {
            return;
        }
        self.touch();
        let a = self.boundary(from);
        let b = self.boundary(to);
        let removed: Vec<Item> = self.items.drain(a..b).collect();
        if self.items.is_empty() && self.end.is_none() {
            // Keep the deleted text's formatting for the empty line.
            if let Some(Item::Run { rpr: Some(r), .. }) = removed.iter().find(|i| matches!(i, Item::Run { .. })) {
                self.end = rename(r, "endParaRPr").ok();
            }
        }
        self.merge();
    }

    /// Split at `o`: this paragraph keeps the text before, the returned one gets the rest.
    pub fn split(&mut self, o: usize) -> Para {
        self.touch();
        let b = self.boundary(o.min(self.len()));
        let rest = self.items.split_off(b);
        let mut next = Para { orig: None, ppr: self.ppr.clone(), items: rest, end: self.end.clone(), a: self.a.clone() };
        if next.items.is_empty() && next.end.is_none() {
            next.end = self.rpr_at(self.items.len()).and_then(|r| rename(&r, "endParaRPr").ok());
        }
        if self.items.is_empty() && self.end.is_none() {
            self.end = next.rpr_at(0).and_then(|r| rename(&r, "endParaRPr").ok());
        }
        self.merge();
        next.merge();
        next
    }

    /// Append another paragraph's content (joining two paragraphs).
    pub fn join(&mut self, next: Para) {
        self.touch();
        self.items.extend(next.items);
        if next.end.is_some() {
            self.end = next.end;
        }
        self.merge();
    }

    /// Apply run formatting to `[from, to)`. An empty range on an empty
    /// paragraph formats its paragraph mark, so what's typed next has it.
    pub fn format(&mut self, from: usize, to: usize, set: &Json) -> Result<(), String> {
        let (from, to) = (from.min(self.len()), to.min(self.len()));
        if from == to {
            if self.is_empty() {
                self.touch();
                let a = self.a.clone();
                let end = self.end.clone().unwrap_or_else(|| format!("<{a}:endParaRPr/>"));
                self.end = Some(apply_rpr(&end, set, &a)?);
            }
            return Ok(());
        }
        self.touch();
        let a = self.boundary(from);
        let b = self.boundary(to);
        let prefix = self.a.clone();
        for i in &mut self.items[a..b] {
            if let Item::Run { rpr, .. } = i {
                let cur = rpr.clone().unwrap_or_else(|| format!(r#"<{prefix}:rPr lang="en-US" dirty="0"/>"#));
                *rpr = Some(apply_rpr(&cur, set, &prefix)?);
            }
        }
        if b == self.items.len() {
            // Formatting up to the end of a paragraph carries to its mark.
            if let Some(e) = self.end.clone() {
                self.end = Some(apply_rpr(&e, set, &prefix)?);
            }
        }
        self.merge();
        Ok(())
    }

    /// Format the whole paragraph, mark included (a shape formatted as a whole).
    pub fn format_all(&mut self, set: &Json) -> Result<(), String> {
        let n = self.len();
        if n == 0 {
            return self.format(0, 0, set);
        }
        self.format(0, n, set)?;
        if self.end.is_none() {
            let a = self.a.clone();
            self.end = Some(apply_rpr(&format!(r#"<{a}:endParaRPr lang="en-US" dirty="0"/>"#), set, &a)?);
        }
        Ok(())
    }

    /// Set paragraph properties: `algn` (`l`, `ctr`, `r`, `just`) or null.
    pub fn set_ppr(&mut self, set: &Json) -> Result<(), String> {
        let a = self.a.clone();
        let mut ppr = self.ppr.clone().unwrap_or_else(|| format!("<{a}:pPr/>"));
        if let Some(v) = set.get("algn") {
            let v = match v {
                Json::Null => None,
                Json::Str(s) if ["l", "ctr", "r", "just"].contains(&s.as_str()) => Some(s.as_str()),
                _ => return Err("algn must be l, ctr, r, just or null".into()),
            };
            ppr = set_attr(&ppr, "algn", v)?;
        }
        if self.ppr.as_deref() != Some(ppr.as_str()) {
            self.touch();
            self.ppr = Some(ppr);
        }
        Ok(())
    }

    /// Merge neighbouring runs that format alike, and drop empty ones.
    fn merge(&mut self) {
        let mut out: Vec<Item> = Vec::with_capacity(self.items.len());
        for i in self.items.drain(..) {
            if let Item::Run { text, .. } = &i {
                if text.is_empty() {
                    continue;
                }
            }
            if let (Some(Item::Run { rpr: pr, text: pt }), Item::Run { rpr, text }) = (out.last_mut(), &i) {
                if pr == rpr {
                    pt.push_str(text);
                    continue;
                }
            }
            out.push(i);
        }
        self.items = out;
    }
}

/// Apply a JSON formatting set (`b`, `i`, `u`, `s`, `sz`, `color`, `font`)
/// to run properties XML (`a:rPr` or `a:endParaRPr`). Values are checked;
/// null removes the setting.
pub fn apply_rpr(rpr: &str, set: &Json, a: &str) -> Result<String, String> {
    let Json::Obj(items) = set else { return Err("set must be an object".into()) };
    let mut x = rpr.to_string();
    for (k, v) in items {
        let flag = |on: &str, off: &str| -> Result<Option<String>, String> {
            match v {
                Json::Null => Ok(None),
                Json::Bool(b) => Ok(Some(if *b { on.to_string() } else { off.to_string() })),
                _ => Err(format!("{k} must be true, false or null")),
            }
        };
        x = match k.as_str() {
            "b" => set_attr(&x, "b", flag("1", "0")?.as_deref())?,
            "i" => set_attr(&x, "i", flag("1", "0")?.as_deref())?,
            "u" => set_attr(&x, "u", flag("sng", "none")?.as_deref())?,
            "s" => set_attr(&x, "strike", flag("sngStrike", "noStrike")?.as_deref())?,
            "sz" => match v {
                Json::Null => set_attr(&x, "sz", None)?,
                Json::Num(n) if (100.0..=400_000.0).contains(n) => set_attr(&x, "sz", Some(&(n.round() as i64).to_string()))?,
                _ => return Err("sz is in hundredths of a point, 1 to 4000 points".into()),
            },
            "color" => match v {
                Json::Null => set_child(&x, RPR_ORDER, FILLS, None)?,
                Json::Str(s) => {
                    let hex = crate::color::hex6(s).ok_or("color must be six hex digits")?;
                    set_child(&x, RPR_ORDER, FILLS, Some(&format!(r#"<{a}:solidFill><{a}:srgbClr val="{hex}"/></{a}:solidFill>"#)))?
                }
                _ => return Err("color must be six hex digits or null".into()),
            },
            "font" => match v {
                Json::Null => set_child(&x, RPR_ORDER, &["latin", "cs"], None)?,
                Json::Str(s) if font_ok(s) => {
                    let f = crate::xml::esc_attr(s);
                    let with_latin = set_child(&x, RPR_ORDER, &["latin"], Some(&format!(r#"<{a}:latin typeface="{f}"/>"#)))?;
                    set_child(&with_latin, RPR_ORDER, &["cs"], Some(&format!(r#"<{a}:cs typeface="{f}"/>"#)))?
                }
                _ => return Err("font must be a font name or null".into()),
            },
            _ => return Err(format!("unknown formatting {k}")),
        };
    }
    Ok(x)
}

/// A font name the editor may set: printable, short.
pub fn font_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_alphanumeric() || " ._-".contains(c))
}

impl Body {
    /// The body in `txbody`, an element of `src`.
    pub fn read(src: &str, txbody: &Node) -> Body {
        let a = txbody.find("bodyPr").map(|b| crate::xml::prefix(&b.name).to_string()).unwrap_or_else(|| "a".into());
        let ps: Vec<&Node> = txbody.children.iter().filter(|c| c.is("p")).collect();
        let span = match (ps.first(), ps.last()) {
            (Some(f), Some(l)) => (f.start, l.end),
            _ => (txbody.close_start, txbody.close_start),
        };
        Body { paras: ps.iter().map(|p| Para::read(src, p)).collect(), span, a }
    }

    /// The source XML with this body's paragraphs written in.
    pub fn write_into(&self, src: &str) -> String {
        let mut paras = self.paras.clone();
        if paras.is_empty() {
            // A text body needs at least one paragraph.
            paras.push(Para::new(&self.a, None, "", None, None));
        }
        let text: String = paras.iter().map(Para::xml).collect();
        splice(src, vec![(self.span.0, self.span.1, text)])
    }

    pub fn a(&self) -> &str {
        &self.a
    }

    fn clamp(&self, p: usize, o: usize) -> (usize, usize) {
        let p = p.min(self.paras.len().saturating_sub(1));
        (p, o.min(self.paras.get(p).map_or(0, Para::len)))
    }

    /// Insert text at `(p, o)`; `\n` starts a paragraph. Returns where the text ends.
    pub fn insert(&mut self, at: (usize, usize), text: &str) -> (usize, usize) {
        if self.paras.is_empty() {
            self.paras.push(Para::new(&self.a, None, "", None, None));
        }
        let (mut p, mut o) = self.clamp(at.0, at.1);
        for (k, line) in text.split('\n').enumerate() {
            if k > 0 {
                let next = self.paras[p].split(o);
                self.paras.insert(p + 1, next);
                p += 1;
                o = 0;
            }
            self.paras[p].insert(o, line);
            o += u16len(line);
        }
        (p, o)
    }

    /// Delete between two positions (in either order).
    pub fn delete(&mut self, a: (usize, usize), b: (usize, usize)) {
        if self.paras.is_empty() {
            return;
        }
        let (a, b) = (self.clamp(a.0, a.1), self.clamp(b.0, b.1));
        let (from, to) = if a <= b { (a, b) } else { (b, a) };
        if from.0 == to.0 {
            self.paras[from.0].delete(from.1, to.1);
            return;
        }
        let len = self.paras[from.0].len();
        self.paras[from.0].delete(from.1, len);
        self.paras[to.0].delete(0, to.1);
        let tail = self.paras.remove(to.0);
        self.paras.drain(from.0 + 1..to.0);
        self.paras[from.0].join(tail);
    }

    /// Format between two positions; `None` formats everything.
    pub fn format(&mut self, range: Option<((usize, usize), (usize, usize))>, set: &Json) -> Result<(), String> {
        let Some((a, b)) = range else {
            for p in &mut self.paras {
                p.format_all(set)?;
            }
            return Ok(());
        };
        let (a, b) = (self.clamp(a.0, a.1), self.clamp(b.0, b.1));
        let (from, to) = if a <= b { (a, b) } else { (b, a) };
        for (p, para) in self.paras.iter_mut().enumerate().take(to.0 + 1).skip(from.0) {
            let s = if p == from.0 { from.1 } else { 0 };
            let e = if p == to.0 { to.1 } else { para.len() };
            para.format(s, e, set)?;
        }
        Ok(())
    }

    /// Set paragraph properties on paragraphs `from..=to`; `None`: all.
    pub fn para(&mut self, range: Option<(usize, usize)>, set: &Json) -> Result<(), String> {
        let n = self.paras.len();
        let (a, b) = range.map_or((0, n.saturating_sub(1)), |(a, b)| (a.min(b), a.max(b).min(n.saturating_sub(1))));
        for p in self.paras.iter_mut().take(b + 1).skip(a) {
            p.set_ppr(set)?;
        }
        Ok(())
    }

    /// Replace the text with plain text (`\n` between paragraphs), keeping
    /// paragraphs whose text didn't change as they were.
    pub fn set_plain(&mut self, text: &str) {
        let lines: Vec<&str> = text.split('\n').collect();
        let mut out = Vec::with_capacity(lines.len());
        for (i, line) in lines.iter().enumerate() {
            match self.paras.get(i) {
                Some(p) if p.text() == *line => out.push(p.clone()),
                Some(p) => {
                    let rpr = p.items.iter().find_map(|it| if let Item::Run { rpr, .. } = it { rpr.clone() } else { None });
                    let mut n = Para::new(&self.a, p.ppr.clone(), "", None, p.end.clone());
                    if !line.is_empty() {
                        // An empty run carries the old first run's formatting into the new text.
                        n.items.push(Item::Run { rpr: rpr.or_else(|| p.end.as_ref().and_then(|e| rename(e, "rPr").ok())), text: String::new() });
                        n.insert(0, line);
                    }
                    out.push(n);
                }
                None => {
                    let template = out.last().cloned().unwrap_or_else(|| Para::new(&self.a, None, "", None, None));
                    let mut n = Para::new(&self.a, template.ppr.clone(), "", None, template.end.clone());
                    n.insert(0, line);
                    out.push(n);
                }
            }
        }
        self.paras = out;
    }

    pub fn plain(&self) -> String {
        self.paras.iter().map(Para::plain).collect::<Vec<_>>().join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(x: &str) -> (String, Body) {
        let n = parse(x).unwrap();
        let b = Body::read(x, &n);
        (x.to_string(), b)
    }

    const B: &str = r#"<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:pPr lvl="1"/><a:r><a:rPr lang="en-GB" b="1"/><a:t>Hello </a:t></a:r><a:r><a:rPr lang="en-GB"/><a:t>world</a:t></a:r><a:endParaRPr lang="en-GB"/></a:p><a:p><a:r><a:rPr lang="en-GB"/><a:t>Second</a:t></a:r></a:p></p:txBody>"#;

    #[test]
    fn unedited_bodies_write_back_unchanged() {
        let (src, b) = body(B);
        assert_eq!(b.write_into(&src), src);
        assert_eq!(b.paras[0].text(), "Hello world");
    }

    #[test]
    fn typing_joins_the_run_before() {
        let (src, mut b) = body(B);
        assert_eq!(b.insert((0, 6), "big "), (0, 10));
        assert_eq!(b.paras[0].text(), "Hello big world");
        assert!(matches!(&b.paras[0].items[0], Item::Run { text, .. } if text == "Hello big "));
        // The second paragraph is written exactly as it was read.
        let out = b.write_into(&src);
        assert!(out.contains(r#"<a:p><a:r><a:rPr lang="en-GB"/><a:t>Second</a:t></a:r></a:p>"#));
    }

    #[test]
    fn enter_splits_and_backspace_joins() {
        let (_, mut b) = body(B);
        assert_eq!(b.insert((0, 5), "\n"), (1, 0));
        assert_eq!(b.paras.len(), 3);
        assert_eq!(b.paras[1].text(), " world");
        assert_eq!(b.paras[1].ppr.as_deref(), Some(r#"<a:pPr lvl="1"/>"#));
        b.delete((0, 5), (1, 0));
        assert_eq!(b.paras.len(), 2);
        assert_eq!(b.paras[0].text(), "Hello world");
        b.delete((0, 3), (1, 2));
        assert_eq!(b.paras[0].text(), "Helcond");
    }

    #[test]
    fn line_breaks_and_formatting() {
        let (_, mut b) = body(B);
        b.insert((1, 6), "\u{b}x");
        assert_eq!(b.paras[1].text(), "Second\u{b}x");
        assert!(b.paras[1].xml().contains("<a:br><a:rPr lang=\"en-GB\"/></a:br>"));
        b.format(Some(((0, 0), (0, 5))), &Json::parse(r#"{"i":true,"color":"ff0000","sz":2400}"#).unwrap()).unwrap();
        let x = b.paras[0].xml();
        assert!(x.contains(r#"<a:rPr lang="en-GB" b="1" i="1" sz="2400"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:rPr><a:t>Hello</a:t>"#), "{x}");
        assert!(b.format(None, &Json::parse(r#"{"color":"url(x)"}"#).unwrap()).is_err());
    }

    #[test]
    fn emptied_paragraphs_keep_formatting_for_the_next_text() {
        let (_, mut b) = body(r#"<p:txBody><a:bodyPr/><a:p><a:r><a:rPr sz="4400"/><a:t>Title</a:t></a:r></a:p></p:txBody>"#);
        b.delete((0, 0), (0, 5));
        assert_eq!(b.paras[0].end.as_deref(), Some(r#"<a:endParaRPr sz="4400"/>"#));
        b.insert((0, 0), "New");
        assert!(b.paras[0].xml().contains(r#"<a:r><a:rPr sz="4400"/><a:t>New</a:t></a:r>"#));
    }

    #[test]
    fn plain_text_keeps_unchanged_paragraphs() {
        let (_, mut b) = body(B);
        let first = b.paras[0].clone();
        b.set_plain("Hello world\nChanged\nThird");
        assert_eq!(b.paras[0], first);
        assert_eq!(b.plain(), "Hello world\nChanged\nThird");
        assert!(b.paras[1].xml().contains(r#"<a:rPr lang="en-GB"/><a:t>Changed</a:t>"#));
    }

    #[test]
    fn alignment_is_checked() {
        let (_, mut b) = body(B);
        b.para(None, &Json::parse(r#"{"algn":"ctr"}"#).unwrap()).unwrap();
        assert_eq!(b.paras[0].ppr.as_deref(), Some(r#"<a:pPr lvl="1" algn="ctr"/>"#));
        assert_eq!(b.paras[1].ppr.as_deref(), Some(r#"<a:pPr algn="ctr"/>"#));
        assert!(b.para(None, &Json::parse(r#"{"algn":"x\" onload=\""}"#).unwrap()).is_err());
    }
}
