//! The presentation: import (following relationships from the package root,
//! never assuming part names) and export (diffing against the source and
//! rewriting only what changed).
//!
//! Masters, layouts and themes are read-only here. Each slide keeps its XML
//! as text: edits splice it (`ops.rs`), so a slide whose text matches what
//! was read is written back by copying the original part, and undoing every
//! edit gives back the original file byte for byte.

use std::collections::{HashMap, HashSet};

use crate::color::{ClrMap, Scheme};
use crate::package::{PackageEdit, REL};
use crate::text::Body;
use crate::xml::{parse, rels, rels_path, Node, Rel};
use crate::zip::Zip;

/// Largest file or picture we take, matching the embedding protocol.
pub const MAX_FILE: usize = 25 * 1024 * 1024;
/// Most slides in one presentation.
pub const MAX_SLIDES: usize = 5000;

pub const CT_SLIDE: &str = "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";
pub const CT_NOTES: &str = "application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml";
pub const CT_NOTES_MASTER: &str = "application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml";
pub const CT_THEME: &str = "application/vnd.openxmlformats-officedocument.theme+xml";
pub const NS_P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
pub const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

/// Pictures the editor shows and inserts: extension and MIME type.
pub const IMAGE_TYPES: &[(&str, &str)] = &[("png", "image/png"), ("jpeg", "image/jpeg"), ("jpg", "image/jpeg"), ("gif", "image/gif"), ("bmp", "image/bmp")];

/// A read-only part: its path, text, parsed root and relationships.
#[derive(Debug, Clone)]
pub struct Xml {
    pub path: String,
    pub src: String,
    pub root: Node,
    pub rels: Vec<Rel>,
}

impl Xml {
    fn read(zip: &Zip, path: &str) -> Result<Xml, String> {
        let src = text_part(zip, path)?;
        let root = parse(&src).map_err(|e| format!("{path}: {e}"))?;
        let rp = rels_path(path);
        let rels = if zip.has(&rp) { rels(path, &text_part(zip, &rp)?)? } else { Vec::new() };
        Ok(Xml { path: path.to_string(), src, root, rels })
    }

    pub fn rel(&self, id: &str) -> Option<&Rel> {
        self.rels.iter().find(|r| r.id == id)
    }

    pub fn rel_of(&self, kind: &str) -> Option<&Rel> {
        self.rels.iter().find(|r| r.is(kind) && !r.external)
    }
}

fn text_part(zip: &Zip, path: &str) -> Result<String, String> {
    let b = zip.read(path)?;
    let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b);
    String::from_utf8(b.to_vec()).map_err(|_| format!("{path} isn't UTF-8"))
}

/// The relationship id attribute (`r:id`), told apart from a plain `id`.
pub fn rid(n: &Node) -> Option<&str> {
    n.attrs.iter().find(|(k, _)| k.contains(':') && crate::xml::local(k) == "id").map(|(_, v)| v.as_str())
}

#[derive(Debug, Clone, Default)]
pub struct Theme {
    pub scheme: Scheme,
    pub major: String,
    pub minor: String,
    /// Line widths of the theme's line styles (`a:lnStyleLst`), in EMU.
    pub ln_w: Vec<f64>,
}

impl Theme {
    fn read(x: &Xml) -> Theme {
        let r = &x.root;
        let font = |which: &str| r.find(which).and_then(|f| f.child("latin")).and_then(|l| l.attr("typeface")).unwrap_or("").to_string();
        Theme {
            scheme: r.find("clrScheme").map(Scheme::read).unwrap_or_default(),
            major: font("majorFont"),
            minor: font("minorFont"),
            ln_w: r.find("lnStyleLst").map(|l| l.children.iter().map(|c| crate::el::attr_num(c, "w").unwrap_or(9525.0)).collect()).unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Master {
    pub x: Xml,
    pub theme: Theme,
    pub map: ClrMap,
}

#[derive(Debug, Clone)]
pub struct Layout {
    pub x: Xml,
    pub master: usize,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Slide {
    /// Stable while the presentation is open; operations name slides by it.
    pub id: String,
    /// The part it was read from (None for a slide added in the editor).
    pub part: Option<String>,
    pub xml: String,
    /// Its layout's part.
    pub layout: String,
    /// Its relationships, as read (or copied, for a duplicate).
    pub rels: Vec<Rel>,
    /// Its notes slide's XML (`""`: none).
    pub notes: String,
    pub rev: u64,
}

/// A picture added in the editor, written to the package on export.
#[derive(Debug, Clone)]
pub struct Media {
    pub rid: String,
    pub ext: String,
    pub bytes: Vec<u8>,
}

/// How a source slide was, to tell what changed.
#[derive(Debug, Clone)]
struct Orig {
    xml: String,
    notes: String,
    notes_part: Option<String>,
    /// Its `p:sldId` in presentation.xml, as written, and its numeric id.
    sld_id: String,
    num: u32,
}

pub struct Pres {
    pub pres: Xml,
    pub masters: Vec<Master>,
    pub layouts: Vec<Layout>,
    pub slides: Vec<Slide>,
    pub size: (i64, i64),
    orig_size: (i64, i64),
    orig: HashMap<String, Orig>,
    /// Source slide parts in their original order.
    orig_order: Vec<String>,
    pub notes_master: Option<String>,
    pub media: Vec<Media>,
    /// Lower-cased names of every part in the source package.
    pub parts: HashSet<String>,
    pub rev: u64,
    next_id: u64,
    /// This copy's share of the id space while co-editing (0 alone), so
    /// copies adding slides and shapes at once never mint the same id.
    pub site: u32,
    /// `ppt/tableStyles.xml` (or wherever the presentation's relationship points).
    pub table_styles: Option<Xml>,
    /// SmartArt drawings, by part.
    pub extra: HashMap<String, Xml>,
    /// SmartArt data part → the id of its drawing's relationship from the slide.
    pub diagram_drawings: HashMap<String, String>,
}

impl Pres {
    pub fn open(bytes: &[u8]) -> Result<Pres, String> {
        let zip = Zip::open(bytes)?;
        let root_rels = rels("", &text_part(&zip, "_rels/.rels")?)?;
        let main = root_rels.iter().find(|r| r.is("officeDocument") && !r.external).ok_or("not a presentation: no main part")?;
        let pres = Xml::read(&zip, &main.target)?;
        if !pres.root.is("presentation") {
            return Err("not a presentation: the main part isn't one".into());
        }
        let mut p = Pres {
            masters: Vec::new(),
            layouts: Vec::new(),
            slides: Vec::new(),
            size: (12_192_000, 6_858_000),
            orig_size: (0, 0),
            orig: HashMap::new(),
            orig_order: Vec::new(),
            notes_master: None,
            media: Vec::new(),
            parts: zip.order.iter().map(|n| n.to_ascii_lowercase()).collect(),
            rev: 1,
            next_id: 1,
            site: 0,
            table_styles: None,
            extra: HashMap::new(),
            diagram_drawings: HashMap::new(),
            pres,
        };
        if let Some(sz) = p.pres.root.child("sldSz") {
            let n = |k: &str| crate::el::attr_num(sz, k).map(|v| v as i64).filter(|v| (914_400..=51_206_400).contains(v));
            p.size = (n("cx").unwrap_or(p.size.0), n("cy").unwrap_or(p.size.1));
        }
        p.orig_size = p.size;
        let ids = |p: &Pres, list: &str| -> Vec<String> { p.pres.root.child(list).map(|l| l.children.iter().filter_map(|c| rid(c).map(str::to_string)).collect()).unwrap_or_default() };
        for id in ids(&p, "sldMasterIdLst") {
            if let Some(r) = p.pres.rel(&id).filter(|r| r.is("slideMaster")) {
                let t = r.target.clone();
                p.load_master(&zip, &t)?;
            }
        }
        if let Some(id) = ids(&p, "notesMasterIdLst").first() {
            p.notes_master = p.pres.rel(id).filter(|r| r.is("notesMaster") && !r.external).map(|r| r.target.clone());
        }
        let list = p.pres.root.child("sldIdLst").map(|l| l.children.clone()).unwrap_or_default();
        if list.len() > MAX_SLIDES {
            return Err("the presentation has too many slides".into());
        }
        for s in &list {
            let Some(id) = rid(s) else { continue };
            let Some(r) = p.pres.rel(id).filter(|r| r.is("slide") && !r.external) else { continue };
            let path = r.target.clone();
            let x = Xml::read(&zip, &path)?;
            let layout = x.rel_of("slideLayout").map(|r| r.target.clone()).ok_or_else(|| format!("{path} has no layout"))?;
            p.load_layout(&zip, &layout)?;
            let notes_part = x.rel_of("notesSlide").map(|r| r.target.clone()).filter(|n| zip.has(n));
            let notes = match &notes_part {
                Some(n) => text_part(&zip, n)?,
                None => String::new(),
            };
            p.load_diagrams(&zip, &x)?;
            let num = crate::el::attr_num(s, "id").map(|v| v as u32).unwrap_or(0);
            p.orig.insert(path.clone(), Orig { xml: x.src.clone(), notes: notes.clone(), notes_part, sld_id: s.xml(&p.pres.src).to_string(), num });
            p.orig_order.push(path.clone());
            let id = p.new_id();
            p.slides.push(Slide { id, part: Some(path), xml: x.src, layout, rels: x.rels, notes, rev: 1 });
        }
        if let Some(t) = p.pres.rel_of("tableStyles").map(|r| r.target.clone()).filter(|t| zip.has(t)) {
            p.table_styles = Xml::read(&zip, &t).ok();
        }
        if p.layouts.is_empty() {
            return Err("the presentation has no slide layouts".into());
        }
        Ok(p)
    }

    /// SmartArt on a slide: its saved drawing, to show it as shapes.
    fn load_diagrams(&mut self, zip: &Zip, slide: &Xml) -> Result<(), String> {
        for r in slide.rels.iter().filter(|r| !r.external && zip.has(&r.target)) {
            if r.kind.ends_with("/diagramDrawing") && !self.extra.contains_key(&r.target) {
                if let Ok(x) = Xml::read(zip, &r.target) {
                    self.extra.insert(r.target.clone(), x);
                }
            }
            if r.kind.ends_with("/diagramData") {
                if let Ok(x) = Xml::read(zip, &r.target) {
                    if let Some(id) = x.root.find("dataModelExt").and_then(|e| e.attr("relId")) {
                        self.diagram_drawings.insert(r.target.clone(), id.to_string());
                    }
                }
            }
        }
        Ok(())
    }

    fn load_master(&mut self, zip: &Zip, path: &str) -> Result<usize, String> {
        if let Some(i) = self.masters.iter().position(|m| m.x.path == path) {
            return Ok(i);
        }
        let x = Xml::read(zip, path)?;
        let theme = match x.rel_of("theme") {
            Some(t) if zip.has(&t.target) => Theme::read(&Xml::read(zip, &t.target)?),
            _ => Theme::default(),
        };
        let map = x.root.child("clrMap").map(ClrMap::read).unwrap_or_default();
        let layouts: Vec<String> = x.root.child("sldLayoutIdLst").map(|l| l.children.iter().filter_map(|c| rid(c).and_then(|id| x.rel(id)).filter(|r| r.is("slideLayout") && !r.external).map(|r| r.target.clone())).collect()).unwrap_or_default();
        self.masters.push(Master { x, theme, map });
        let i = self.masters.len() - 1;
        for l in layouts {
            if zip.has(&l) {
                self.load_layout(zip, &l)?;
            }
        }
        Ok(i)
    }

    fn load_layout(&mut self, zip: &Zip, path: &str) -> Result<(), String> {
        if self.layouts.iter().any(|l| l.x.path == path) {
            return Ok(());
        }
        let x = Xml::read(zip, path)?;
        let m = x.rel_of("slideMaster").map(|r| r.target.clone()).ok_or_else(|| format!("{path} has no master"))?;
        // Loading the master loads the layouts it lists, this one among them.
        let master = self.load_master(zip, &m)?;
        if self.layouts.iter().any(|l| l.x.path == path) {
            return Ok(());
        }
        let name = x.root.child("cSld").and_then(|c| c.attr("name")).unwrap_or("").to_string();
        self.layouts.push(Layout { x, master, name });
        Ok(())
    }

    pub fn new_id(&mut self) -> String {
        let id = format!("s{}", self.next_id);
        self.next_id += 1;
        id
    }

    /// Reserve ids up to `id` (an id an operation carries), so new ones don't
    /// collide. Co-editing, only ids in this site's own range count: another
    /// site's would move this one into its range.
    pub fn saw_id(&mut self, id: &str) {
        if let Some(n) = id.strip_prefix('s').and_then(|n| n.parse::<u64>().ok()) {
            if self.site == 0 || n >> 32 == self.site as u64 {
                self.next_id = self.next_id.max(n + 1);
            }
        }
    }

    /// Mint slide ids from a range of this site's own (the high 32 bits), and
    /// shape ids likewise (`shape_id`), carrying on after any made before.
    pub fn set_site(&mut self, site: u32) {
        self.site = site;
        if site == 0 {
            return;
        }
        let base = (site as u64) << 32;
        self.next_id = base.max(1);
        let ids: Vec<String> = self.slides.iter().map(|s| s.id.clone()).collect();
        for id in ids {
            self.saw_id(&id);
        }
    }

    /// An id for a new shape on a slide (its root element): alone, one more
    /// than the highest there; co-editing, the next in this site's range of
    /// 10,000 (shape ids are 32-bit).
    pub fn shape_id(&self, root: &crate::xml::Node) -> u32 {
        if self.site == 0 {
            return crate::shape::max_id(root) + 1;
        }
        let base = 2_000_000 + (self.site % 200_000) * 10_000;
        let mut m = base;
        fn walk(n: &crate::xml::Node, lo: u32, m: &mut u32) {
            if n.is("cNvPr") {
                if let Some(v) = crate::el::attr_num(n, "id").map(|v| v.clamp(0.0, u32::MAX as f64) as u32).filter(|v| (lo..lo + 10_000).contains(v)) {
                    *m = (*m).max(v);
                }
            }
            for c in &n.children {
                walk(c, lo, m);
            }
        }
        walk(root, base, &mut m);
        m + 1
    }

    pub fn bump(&mut self) -> u64 {
        self.rev += 1;
        self.rev
    }

    pub fn slide(&self, id: &str) -> Result<&Slide, String> {
        self.slides.iter().find(|s| s.id == id).ok_or_else(|| format!("no slide {id}"))
    }

    pub fn slide_mut(&mut self, id: &str) -> Result<&mut Slide, String> {
        self.slides.iter_mut().find(|s| s.id == id).ok_or_else(|| format!("no slide {id}"))
    }

    pub fn index(&self, id: &str) -> Result<usize, String> {
        self.slides.iter().position(|s| s.id == id).ok_or_else(|| format!("no slide {id}"))
    }

    pub fn layout(&self, path: &str) -> Option<&Layout> {
        self.layouts.iter().find(|l| l.x.path == path)
    }

    /// Whether `part` is a source slide that isn't in the deck now (so a
    /// snapshot may restore it as itself).
    pub fn source_slide_free(&self, part: &str) -> bool {
        self.orig.contains_key(part) && !self.slides.iter().any(|s| s.part.as_deref() == Some(part))
    }

    pub fn has_part(&self, path: &str) -> bool {
        self.parts.contains(&path.to_ascii_lowercase())
    }

    /// Whether anything differs from the file as opened.
    pub fn changed(&self) -> bool {
        if self.size != self.orig_size || self.slides.len() != self.orig_order.len() {
            return true;
        }
        self.slides.iter().zip(&self.orig_order).any(|(s, o)| s.part.as_deref() != Some(o.as_str()) || self.orig.get(o).is_none_or(|g| g.xml != s.xml || g.notes != s.notes))
    }

    /// The notes slide's plain text: its body placeholder's paragraphs.
    pub fn notes_text(notes: &str) -> String {
        let Ok(root) = parse(notes) else { return String::new() };
        notes_body(&root).and_then(|sp| sp.child("txBody")).map(|tb| Body::read(notes, tb).plain()).unwrap_or_default()
    }

    // ---- Export -----------------------------------------------------------

    /// The presentation as a `.pptx`, given the file it was opened from.
    pub fn export(&self, source: &[u8]) -> Result<Vec<u8>, String> {
        if !self.changed() {
            return Ok(source.to_vec());
        }
        let zip = Zip::open(source)?;
        let mut pkg = PackageEdit::new(&zip);
        let pres_path = self.pres.path.clone();
        let kept: HashSet<&str> = self.slides.iter().filter_map(|s| s.part.as_deref()).collect();

        // Slides deleted in the editor go, with their notes.
        for part in &self.orig_order {
            if kept.contains(part.as_str()) {
                continue;
            }
            let o = &self.orig[part];
            pkg.drop(part)?;
            pkg.unrelate(&pres_path, "Target", |t| crate::package::target_path(&pres_path, t).eq_ignore_ascii_case(part))?;
            if let Some(n) = &o.notes_part {
                pkg.drop(n)?;
            }
        }

        let mut notes_master = self.notes_master.clone();
        let mut written_media: HashMap<String, String> = HashMap::new();
        let mut sld_ids: Vec<String> = Vec::new();
        let mut nums: Vec<u32> = Vec::new();
        let mut max_num = self.orig.values().map(|o| o.num).max().unwrap_or(255).max(255);
        let p_prefix = crate::xml::prefix(&self.pres.root.name).to_string();
        let r_prefix = ns_prefix(&self.pres.root, crate::package::REL).unwrap_or_else(|| "r".into());
        for s in &self.slides {
            let (part, new) = match &s.part {
                Some(p) => (p.clone(), false),
                None => (pkg.free_name("ppt/slides/slide{}.xml"), true),
            };
            if new {
                pkg.add(&part, CT_SLIDE, s.xml.clone().into_bytes())?;
                for r in &s.rels {
                    if r.is("notesSlide") {
                        continue;
                    }
                    if r.external {
                        let rel = format!(r#"<Relationship Id="{}" Type="{}" Target="{}" TargetMode="External"/>"#, crate::xml::esc_attr(&r.id), crate::xml::esc_attr(&r.kind), crate::xml::esc_attr(&r.target));
                        pkg.relate_raw(&part, &rel)?;
                    } else {
                        pkg.relate_as(&part, &r.id, &r.kind, &r.target)?;
                    }
                }
                let rid = pkg.relate(&pres_path, "/slide", &part)?;
                max_num += 1;
                sld_ids.push(format!(r#"<{p_prefix}:sldId id="{max_num}" {r_prefix}:id="{rid}"/>"#));
                nums.push(max_num);
            } else {
                let o = &self.orig[&part];
                if o.xml != s.xml {
                    pkg.replace(&part, s.xml.clone().into_bytes());
                }
                sld_ids.push(o.sld_id.clone());
                nums.push(o.num);
            }
            self.write_media(&mut pkg, &part, &s.xml, &s.rels, &mut written_media)?;

            // Notes.
            let (orig_notes, orig_part) = match &s.part {
                Some(p) => (self.orig[p].notes.as_str(), self.orig[p].notes_part.clone()),
                None => ("", None),
            };
            if s.notes == orig_notes && !new {
                continue;
            }
            match orig_part {
                Some(np) if !new => {
                    if s.notes.is_empty() {
                        pkg.drop(&np)?;
                        pkg.unrelate(&part, "Type", |t| t.ends_with("/notesSlide"))?;
                    } else {
                        pkg.replace(&np, s.notes.clone().into_bytes());
                    }
                }
                _ if s.notes.is_empty() => {}
                _ => {
                    let master = match &notes_master {
                        Some(m) => m.clone(),
                        None => {
                            let m = self.add_notes_master(&mut pkg)?;
                            notes_master = Some(m.clone());
                            m
                        }
                    };
                    let np = pkg.free_name("ppt/notesSlides/notesSlide{}.xml");
                    pkg.add(&np, CT_NOTES, s.notes.clone().into_bytes())?;
                    pkg.relate(&np, "/notesMaster", &master)?;
                    pkg.relate(&np, "/slide", &part)?;
                    pkg.relate(&part, "/notesSlide", &np)?;
                }
            }
        }

        // presentation.xml: the slide list, sections, size.
        let mut pres = self.pres.src.clone();
        let orig_ids: Vec<String> = self.orig_order.iter().map(|p| self.orig[p].sld_id.clone()).collect();
        if sld_ids != orig_ids {
            let list = format!("<{p_prefix}:sldIdLst>{}</{p_prefix}:sldIdLst>", sld_ids.concat());
            let new = if sld_ids.is_empty() { None } else { Some(list.as_str()) };
            pres = crate::el::set_child(&pres, PRES_ORDER, &["sldIdLst"], new)?;
            pres = self.fix_sections(&pres, &nums)?;
        }
        if self.size != self.orig_size {
            let root = parse(&pres)?;
            let (cx, cy) = (self.size.0.to_string(), self.size.1.to_string());
            pres = match root.child("sldSz") {
                Some(sz) => {
                    let el = crate::el::set_attrs(sz.xml(&pres), &[("cx", Some(&cx)), ("cy", Some(&cy))])?;
                    crate::xml::splice(&pres, vec![(sz.start, sz.end, el)])
                }
                None => crate::el::set_child(&pres, PRES_ORDER, &[], Some(&format!(r#"<{p_prefix}:sldSz cx="{cx}" cy="{cy}"/>"#)))?,
            };
        }
        if notes_master.is_some() && self.notes_master.is_none() {
            let m = notes_master.unwrap_or_default();
            let rid = pkg.relate(&pres_path, "/notesMaster", &m)?;
            let el = format!(r#"<{p_prefix}:notesMasterIdLst><{p_prefix}:notesMasterId {r_prefix}:id="{rid}"/></{p_prefix}:notesMasterIdLst>"#);
            pres = crate::el::set_child(&pres, PRES_ORDER, &["notesMasterIdLst"], Some(&el))?;
        }
        if pres != self.pres.src {
            pkg.replace(&pres_path, pres.into_bytes());
        }
        pkg.finish()
    }

    /// Add parts for pictures the slide uses that the package doesn't have yet.
    fn write_media(&self, pkg: &mut PackageEdit, part: &str, xml: &str, rels: &[Rel], written: &mut HashMap<String, String>) -> Result<(), String> {
        if self.media.is_empty() {
            return Ok(());
        }
        for m in &self.media {
            if rels.iter().any(|r| r.id == m.rid) || !xml.contains(&format!("\"{}\"", m.rid)) {
                continue;
            }
            let target = match written.get(&m.rid) {
                Some(t) => t.clone(),
                None => {
                    let ext = if m.ext == "jpg" { "jpeg" } else { m.ext.as_str() };
                    let mime = IMAGE_TYPES.iter().find(|(e, _)| *e == ext).map(|(_, t)| *t).unwrap_or("image/png");
                    let path = pkg.free_name(&format!("ppt/media/pptxbase{{}}.{ext}"));
                    pkg.default_type(ext, mime)?;
                    pkg.add_typed(&path, m.bytes.clone());
                    written.insert(m.rid.clone(), path.clone());
                    path
                }
            };
            pkg.relate_as(part, &m.rid, "/image", &target)?;
        }
        Ok(())
    }

    /// A notes master (and a theme for it) for a file that has none.
    fn add_notes_master(&self, pkg: &mut PackageEdit) -> Result<String, String> {
        let theme = pkg.free_name("ppt/theme/theme{}.xml");
        let src_theme = self.masters.first().and_then(|m| m.x.rel_of("theme")).map(|r| r.target.clone());
        let theme_xml = match src_theme {
            Some(t) if pkg.exists(&t) => pkg.read(&t)?,
            _ => crate::template::THEME.as_bytes().to_vec(),
        };
        pkg.add(&theme, CT_THEME, theme_xml)?;
        let path = pkg.free_name("ppt/notesMasters/notesMaster{}.xml");
        pkg.add(&path, CT_NOTES_MASTER, crate::template::NOTES_MASTER.as_bytes().to_vec())?;
        pkg.relate(&path, "/theme", &theme)?;
        Ok(path)
    }

    /// Keep `p14:sectionLst` in step with the slide list: deleted slides
    /// leave their section, new ones join the section of the slide before them.
    fn fix_sections(&self, pres: &str, nums: &[u32]) -> Result<String, String> {
        let root = parse(pres)?;
        let Some(list) = root.find("sectionLst") else { return Ok(pres.to_string()) };
        let sections: Vec<&Node> = list.children.iter().filter(|c| c.is("section")).collect();
        if sections.is_empty() {
            return Ok(pres.to_string());
        }
        let mut owner: HashMap<u32, usize> = HashMap::new();
        for (i, s) in sections.iter().enumerate() {
            for id in s.child("sldIdLst").map(|l| l.children.as_slice()).unwrap_or_default() {
                if let Some(n) = crate::el::attr_num(id, "id") {
                    owner.insert(n as u32, i);
                }
            }
        }
        let mut members: Vec<Vec<u32>> = vec![Vec::new(); sections.len()];
        let mut cur = 0;
        for n in nums {
            if let Some(&o) = owner.get(n) {
                cur = o;
            }
            members[cur].push(*n);
        }
        let mut edits = Vec::new();
        for (i, s) in sections.iter().enumerate() {
            let Some(l) = s.child("sldIdLst") else { continue };
            let pre = crate::xml::prefix(&l.name);
            let q = |n: &str| if pre.is_empty() { n.to_string() } else { format!("{pre}:{n}") };
            let ids: String = members[i].iter().map(|n| format!(r#"<{} id="{n}"/>"#, q("sldId"))).collect();
            let old: Vec<u32> = l.children.iter().filter_map(|c| crate::el::attr_num(c, "id")).map(|v| v as u32).collect();
            if old != members[i] {
                edits.push((l.start, l.end, format!("<{0}>{ids}</{0}>", q("sldIdLst"))));
            }
        }
        Ok(crate::xml::splice(pres, edits))
    }
}

/// Children of `p:presentation` in schema order.
const PRES_ORDER: &[&str] = &[
    "sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz", "notesSz", "smartTags", "embeddedFontLst", "custShowLst", "photoAlbum", "custDataLst", "kinsoku", "defaultTextStyle", "modifyVerifier", "extLst",
];

/// The prefix the root declares for a namespace.
pub fn ns_prefix(root: &Node, ns: &str) -> Option<String> {
    root.attrs.iter().find(|(k, v)| v == ns && k.starts_with("xmlns:")).map(|(k, _)| k["xmlns:".len()..].to_string())
}

/// The notes slide's body placeholder shape.
pub fn notes_body(root: &Node) -> Option<&Node> {
    let tree = root.child("cSld")?.child("spTree")?;
    tree.children.iter().find(|c| c.is("sp") && c.find("ph").is_some_and(|ph| ph.attr("type") == Some("body")))
}

/// A notes slide holding `text`, for a slide that had none.
pub fn new_notes(text: &str) -> String {
    let src = crate::template::NOTES.to_string();
    set_notes(&src, text).unwrap_or(src)
}

/// The notes slide XML with its body text replaced.
pub fn set_notes(notes: &str, text: &str) -> Result<String, String> {
    if notes.is_empty() {
        return Ok(if text.is_empty() { String::new() } else { new_notes(text) });
    }
    let root = parse(notes)?;
    let Some(sp) = notes_body(&root) else {
        // No body placeholder: add one.
        let tree = root.child("cSld").and_then(|c| c.child("spTree")).ok_or("the notes slide has no shape tree")?;
        let a = ns_prefix(&root, NS_A).unwrap_or_else(|| "a".into());
        let p = crate::xml::prefix(&root.name).to_string();
        let mut body_xml = crate::template::notes_body_sp(&p, &a);
        let n = parse(&body_xml)?;
        let tb = n.child("txBody").ok_or("template")?;
        let mut b = Body::read(&body_xml, tb);
        b.set_plain(text);
        body_xml = b.write_into(&body_xml);
        return Ok(crate::xml::splice(notes, vec![(tree.close_start, tree.close_start, body_xml)]));
    };
    let tb = sp.child("txBody").ok_or("the notes placeholder has no text body")?;
    let mut b = Body::read(notes, tb);
    b.set_plain(text);
    Ok(b.write_into(notes))
}

/// `REL` is re-exported so callers can build relationship types.
pub const REL_BASE: &str = REL;
