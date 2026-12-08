//! Every change to a presentation is an operation: versioned JSON that
//! `apply` carries out, returning the operations that undo it. See
//! `docs/operations.md`.
//!
//! Operations carry XML snapshots (a shape, a slide, a notes slide). They're
//! parsed and checked exactly as files are, so an operation is no more
//! trusted than a file. Shapes are addressed by their index in the slide's
//! shape tree; slides by the id the engine gave them (carried by operations
//! that add slides, so every copy agrees), and placed after another slide's
//! id, so `rebase` (co-editing) can move them past each other.

use crate::json::{push_str, Json};
use crate::pres::{Pres, Slide};
use crate::shape::{check_item, items, slide_tree};
use crate::xml::{parse, splice, Rel};

pub const VERSION: u32 = 2;

/// A slide as an operation carries it.
#[derive(Debug, Clone, PartialEq)]
pub struct Snap {
    pub id: String,
    pub xml: String,
    pub layout: String,
    pub rels: Vec<Rel>,
    pub notes: String,
    /// The source part this slide is, when restoring a deleted slide.
    pub part: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// Replace shape `i` of slide `s`.
    Shape { s: String, i: usize, xml: String },
    /// Replace `del` shapes at index `at` with `ins` (each may start with the
    /// whitespace that separated it from the shape before).
    Shapes { s: String, at: usize, del: usize, ins: Vec<String> },
    /// Remove slides `del` and put `ins` right after slide `after` (None: first).
    Slides { after: Option<String>, del: Vec<String>, ins: Vec<Snap> },
    /// Move slide `s` to right after slide `after` (None: first). `was`:
    /// the slide it followed before (None: it was first), so a concurrent
    /// edit placed after it lands where it was.
    Move { s: String, after: Option<String>, was: Option<String> },
    /// Replace slide `s`'s notes slide (`""`: none).
    Notes { s: String, xml: String },
    /// The slide size, in EMU.
    Size { cx: i64, cy: i64 },
    /// Snapshots only: every slide, replacing what's there.
    Deck { slides: Vec<Snap> },
}

impl Op {
    /// Operations only a snapshot carries; a client sending one would replace the presentation.
    pub fn snapshot_only(&self) -> bool {
        matches!(self, Op::Deck { .. })
    }
}

fn opt_id(o: &mut String, key: &str, v: &Option<String>) {
    o.push_str(&format!(",\"{key}\":"));
    match v {
        Some(x) => push_str(o, x),
        None => o.push_str("null"),
    }
}

impl Snap {
    pub fn of(s: &Slide) -> Snap {
        Snap { id: s.id.clone(), xml: s.xml.clone(), layout: s.layout.clone(), rels: s.rels.clone(), notes: s.notes.clone(), part: s.part.clone() }
    }

    fn json(&self, out: &mut String) {
        out.push_str("{\"id\":");
        push_str(out, &self.id);
        out.push_str(",\"xml\":");
        push_str(out, &self.xml);
        out.push_str(",\"layout\":");
        push_str(out, &self.layout);
        out.push_str(",\"rels\":[");
        for (i, r) in self.rels.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("{\"id\":");
            push_str(out, &r.id);
            out.push_str(",\"type\":");
            push_str(out, &r.kind);
            out.push_str(",\"target\":");
            push_str(out, &r.target);
            if r.external {
                out.push_str(",\"ext\":true");
            }
            out.push('}');
        }
        out.push_str("],\"notes\":");
        push_str(out, &self.notes);
        if let Some(p) = &self.part {
            out.push_str(",\"part\":");
            push_str(out, p);
        }
        out.push('}');
    }

    fn from_json(j: &Json) -> Result<Snap, String> {
        let rels = j
            .a("rels")?
            .iter()
            .map(|r| Ok(Rel { id: r.s("id")?.to_string(), kind: r.s("type")?.to_string(), target: r.s("target")?.to_string(), external: r.get("ext").and_then(Json::bool).unwrap_or(false) }))
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Snap {
            id: j.s("id")?.to_string(),
            xml: j.s("xml")?.to_string(),
            layout: j.s("layout")?.to_string(),
            rels,
            notes: j.get("notes").and_then(Json::str).unwrap_or("").to_string(),
            part: j.get("part").and_then(Json::str).map(str::to_string),
        })
    }
}

impl Op {
    pub fn json(&self) -> String {
        let mut o = format!("{{\"v\":{VERSION},\"op\":");
        match self {
            Op::Shape { s, i, xml } => {
                o.push_str("\"shape\",\"s\":");
                push_str(&mut o, s);
                o.push_str(&format!(",\"i\":{i},\"xml\":"));
                push_str(&mut o, xml);
            }
            Op::Shapes { s, at, del, ins } => {
                o.push_str("\"shapes\",\"s\":");
                push_str(&mut o, s);
                o.push_str(&format!(",\"at\":{at},\"del\":{del},\"ins\":["));
                for (k, x) in ins.iter().enumerate() {
                    if k > 0 {
                        o.push(',');
                    }
                    push_str(&mut o, x);
                }
                o.push(']');
            }
            Op::Slides { after, del, ins } => {
                o.push_str("\"slides\"");
                opt_id(&mut o, "after", after);
                o.push_str(",\"del\":[");
                for (k, d) in del.iter().enumerate() {
                    if k > 0 {
                        o.push(',');
                    }
                    push_str(&mut o, d);
                }
                o.push_str("],\"ins\":[");
                for (k, s) in ins.iter().enumerate() {
                    if k > 0 {
                        o.push(',');
                    }
                    s.json(&mut o);
                }
                o.push(']');
            }
            Op::Move { s, after, was } => {
                o.push_str("\"move\",\"s\":");
                push_str(&mut o, s);
                opt_id(&mut o, "after", after);
                opt_id(&mut o, "was", was);
            }
            Op::Deck { slides } => {
                o.push_str("\"deck\",\"slides\":[");
                for (k, sn) in slides.iter().enumerate() {
                    if k > 0 {
                        o.push(',');
                    }
                    sn.json(&mut o);
                }
                o.push(']');
            }
            Op::Notes { s, xml } => {
                o.push_str("\"notes\",\"s\":");
                push_str(&mut o, s);
                o.push_str(",\"xml\":");
                push_str(&mut o, xml);
            }
            Op::Size { cx, cy } => o.push_str(&format!("\"size\",\"cx\":{cx},\"cy\":{cy}")),
        }
        o.push('}');
        o
    }

    pub fn from_json(j: &Json) -> Result<Op, String> {
        if j.u("v")? != VERSION {
            return Err(format!("operation version {} isn't supported", j.u("v")?));
        }
        let idx = |k: &str| j.u(k).map(|v| v as usize);
        Ok(match j.s("op")? {
            "shape" => Op::Shape { s: j.s("s")?.to_string(), i: idx("i")?, xml: j.s("xml")?.to_string() },
            "shapes" => Op::Shapes {
                s: j.s("s")?.to_string(),
                at: idx("at")?,
                del: idx("del")?,
                ins: j.a("ins")?.iter().map(|x| x.str().map(str::to_string).ok_or_else(|| "ins holds XML strings".to_string())).collect::<Result<_, _>>()?,
            },
            "slides" => Op::Slides {
                after: opt(j, "after")?,
                del: j.a("del")?.iter().map(|x| x.str().map(str::to_string).ok_or_else(|| "del holds slide ids".to_string())).collect::<Result<_, _>>()?,
                ins: j.a("ins")?.iter().map(Snap::from_json).collect::<Result<_, _>>()?,
            },
            "move" => Op::Move { s: j.s("s")?.to_string(), after: opt(j, "after")?, was: opt(j, "was")? },
            "deck" => Op::Deck { slides: j.a("slides")?.iter().map(Snap::from_json).collect::<Result<_, _>>()? },
            "notes" => Op::Notes { s: j.s("s")?.to_string(), xml: j.s("xml")?.to_string() },
            "size" => Op::Size { cx: j.u("cx")? as i64, cy: j.u("cy")? as i64 },
            o => return Err(format!("unknown operation {o}")),
        })
    }
}

fn opt(j: &Json, key: &str) -> Result<Option<String>, String> {
    match j.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Str(s)) => Ok(Some(s.clone())),
        _ => Err(format!("\"{key}\" is a slide id or null")),
    }
}

pub fn list_to_json(ops: &[Op]) -> String {
    format!("[{}]", ops.iter().map(Op::json).collect::<Vec<_>>().join(","))
}

pub fn list_from_json(text: &str) -> Result<Vec<Op>, String> {
    Json::parse(text)?.arr().ok_or("expected an array of operations")?.iter().map(Op::from_json).collect()
}

/// Where shape slots start: a slot is a shape and the whitespace before it.
fn slot_starts(xml: &str) -> Result<(Vec<(usize, usize)>, usize), String> {
    let (_, tree) = slide_tree(xml)?;
    let mut prev = tree.open_end;
    let mut slots = Vec::new();
    let mut after_props = tree.open_end;
    for c in &tree.children {
        if matches!(c.local(), "nvGrpSpPr" | "grpSpPr") {
            after_props = c.end;
            prev = c.end;
            continue;
        }
        if c.is("extLst") {
            continue;
        }
        slots.push((prev, c.end));
        prev = c.end;
    }
    Ok((slots, after_props))
}

impl Pres {
    /// Apply one operation; returns what undoes it.
    pub fn apply(&mut self, op: &Op) -> Result<Vec<Op>, String> {
        let rev = self.bump();
        match op {
            Op::Shape { s, i, xml } => {
                check_item(xml)?;
                let slide = self.slide_mut(s)?;
                let (_, tree) = slide_tree(&slide.xml)?;
                let it = items(&tree);
                let n = it.get(*i).ok_or("no such shape")?;
                let old = n.xml(&slide.xml).to_string();
                let new = splice(&slide.xml, vec![(n.start, n.end, xml.clone())]);
                parse(&new)?;
                slide.xml = new;
                slide.rev = rev;
                Ok(vec![Op::Shape { s: s.clone(), i: *i, xml: old }])
            }
            Op::Shapes { s, at, del, ins } => {
                for x in ins {
                    check_item(x)?;
                }
                let slide = self.slide_mut(s)?;
                let (slots, after_props) = slot_starts(&slide.xml)?;
                if *at > slots.len() || *del > slots.len() - at {
                    return Err("no such shapes".into());
                }
                let start = if *at == 0 { after_props } else { slots[at - 1].1 };
                let end = if *del == 0 { start } else { slots[at + del - 1].1 };
                let removed: Vec<String> = slots[*at..at + del].iter().map(|(a, b)| slide.xml[*a..*b].to_string()).collect();
                let new = splice(&slide.xml, vec![(start, end, ins.concat())]);
                parse(&new)?;
                slide.xml = new;
                slide.rev = rev;
                Ok(vec![Op::Shapes { s: s.clone(), at: *at, del: ins.len(), ins: removed }])
            }
            Op::Slides { after, del, ins } => {
                let mut at: Vec<usize> = Vec::new();
                for d in del {
                    let i = self.index(d)?;
                    if at.contains(&i) {
                        return Err(format!("slide {d} is removed twice"));
                    }
                    at.push(i);
                }
                if let Some(a) = after {
                    if del.contains(a) {
                        return Err("slides can't go after a slide being removed".into());
                    }
                    self.index(a)?;
                }
                if self.slides.len() - del.len() + ins.len() > crate::pres::MAX_SLIDES {
                    return Err("too many slides".into());
                }
                at.sort_unstable();
                let mut removed: Vec<(usize, Slide)> = Vec::new();
                for &i in at.iter().rev() {
                    removed.push((i, self.slides.remove(i)));
                }
                removed.reverse();
                let mut added = Vec::new();
                for snap in ins {
                    if let Err(e) = self.check_snap(snap, &added) {
                        // Put back what was taken out, so a failed operation changes nothing.
                        for (i, s) in removed {
                            self.slides.insert(i, s);
                        }
                        return Err(e);
                    }
                    self.saw_id(&snap.id);
                    added.push(Slide { id: snap.id.clone(), part: snap.part.clone(), xml: snap.xml.clone(), layout: snap.layout.clone(), rels: snap.rels.clone(), notes: snap.notes.clone(), rev });
                }
                let pos = match after {
                    Some(a) => self.index(a)? + 1,
                    None => 0,
                };
                let ids: Vec<String> = added.iter().map(|s| s.id.clone()).collect();
                self.slides.splice(pos..pos, added);
                Ok(vec![Op::Slides { after: after.clone(), del: ids, ins: removed.iter().map(|(_, s)| Snap::of(s)).collect() }])
            }
            Op::Move { s, after, .. } => {
                let from = self.index(s)?;
                if after.as_deref() == Some(s.as_str()) {
                    return Err("a slide can't go after itself".into());
                }
                if let Some(a) = after {
                    self.index(a)?;
                }
                let before = from.checked_sub(1).map(|i| self.slides[i].id.clone());
                let slide = self.slides.remove(from);
                let to = match after {
                    Some(a) => self.index(a)? + 1,
                    None => 0,
                };
                self.slides.insert(to, slide);
                self.slides[to].rev = rev;
                Ok(vec![Op::Move { s: s.clone(), after: before.clone(), was: after.clone() }])
            }
            Op::Deck { slides } => {
                if slides.is_empty() || slides.len() > crate::pres::MAX_SLIDES {
                    return Err("a snapshot holds at least one slide".into());
                }
                let old = std::mem::take(&mut self.slides);
                let mut added = Vec::new();
                for snap in slides {
                    if let Err(e) = self.check_snap(snap, &added) {
                        self.slides = old;
                        return Err(e);
                    }
                    self.saw_id(&snap.id);
                    added.push(Slide { id: snap.id.clone(), part: snap.part.clone(), xml: snap.xml.clone(), layout: snap.layout.clone(), rels: snap.rels.clone(), notes: snap.notes.clone(), rev });
                }
                self.slides = added;
                Ok(vec![Op::Deck { slides: old.iter().map(Snap::of).collect() }])
            }
            Op::Notes { s, xml } => {
                if !xml.is_empty() && !parse(xml)?.is("notes") {
                    return Err("notes must be a notes slide".into());
                }
                let slide = self.slide_mut(s)?;
                let old = std::mem::replace(&mut slide.notes, xml.clone());
                slide.rev = rev;
                Ok(vec![Op::Notes { s: s.clone(), xml: old }])
            }
            Op::Size { cx, cy } => {
                let ok = |v: i64| (914_400..=51_206_400).contains(&v);
                if !ok(*cx) || !ok(*cy) {
                    return Err("slides are 1 to 56 inches on a side".into());
                }
                let old = self.size;
                self.size = (*cx, *cy);
                for s in &mut self.slides {
                    s.rev = rev;
                }
                Ok(vec![Op::Size { cx: old.0, cy: old.1 }])
            }
        }
    }

    /// A slide snapshot an operation brings, checked as a file's slide would be.
    fn check_snap(&self, snap: &Snap, added: &[Slide]) -> Result<(), String> {
        if self.slides.iter().chain(added).any(|s| s.id == snap.id) || snap.id.is_empty() || snap.id.len() > 32 {
            return Err(format!("slide {} already exists", snap.id));
        }
        let root = parse(&snap.xml)?;
        if !root.is("sld") {
            return Err("a slide snapshot must be a slide".into());
        }
        if self.layout(&snap.layout).is_none() {
            return Err(format!("no layout {}", snap.layout));
        }
        if !snap.notes.is_empty() && !parse(&snap.notes)?.is("notes") {
            return Err("notes must be a notes slide".into());
        }
        for r in &snap.rels {
            if !r.external && !self.has_part(&r.target) {
                return Err(format!("no part {}", r.target));
            }
            if r.id.is_empty() || r.id.len() > 64 || !r.kind.starts_with("http") {
                return Err("bad relationship".into());
            }
        }
        if let Some(part) = &snap.part {
            if !self.source_slide_free(part) || added.iter().any(|s| s.part.as_deref() == Some(part)) {
                return Err(format!("{part} can't be restored"));
            }
        }
        Ok(())
    }

    /// Operations that rebuild this presentation from the file it was opened
    /// from: its size, then every slide.
    pub fn snapshot_ops(&self) -> Vec<Op> {
        vec![Op::Size { cx: self.size.0, cy: self.size.1 }, Op::Deck { slides: self.slides.iter().map(Snap::of).collect() }]
    }

    /// Apply operations in order, atomically: if one fails, the ones before
    /// it are undone. Returns the undo, newest first.
    pub fn apply_all(&mut self, ops: &[Op]) -> Result<Vec<Op>, String> {
        let mut undo: Vec<Vec<Op>> = Vec::new();
        for op in ops {
            match self.apply(op) {
                Ok(u) => undo.push(u),
                Err(e) => {
                    for u in undo.iter().rev() {
                        for o in u {
                            let _ = self.apply(o);
                        }
                    }
                    return Err(e);
                }
            }
        }
        Ok(undo.into_iter().rev().flatten().collect())
    }
}
