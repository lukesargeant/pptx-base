//! The WebAssembly interface. No bindings generator: the browser copies bytes
//! into memory from `pptx_base_alloc`, calls a function, then reads the
//! result from `out_ptr` / `out_len`. Calls that can fail return 1 with their
//! result in the output buffer, or 0 with an error message there.

use std::cell::RefCell;

use crate::json::Json;
use crate::pres::{Media, Pres, IMAGE_TYPES, MAX_FILE};

thread_local! {
    static PRES: RefCell<Option<Pres>> = const { RefCell::new(None) };
    /// The file the presentation was opened from, so export keeps what's unedited.
    static SOURCE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn set_out(bytes: Vec<u8>) {
    OUT.with(|o| *o.borrow_mut() = bytes);
}

fn done(r: Result<Vec<u8>, String>) -> u32 {
    match r {
        Ok(b) => {
            set_out(b);
            1
        }
        Err(e) => {
            set_out(e.into_bytes());
            0
        }
    }
}

fn with_pres<R>(f: impl FnOnce(&mut Pres) -> Result<R, String>) -> Result<R, String> {
    PRES.with(|d| match d.borrow_mut().as_mut() {
        Some(p) => f(p),
        None => Err("no presentation is open".into()),
    })
}

/// # Safety
/// `ptr` must point to `len` readable bytes.
unsafe fn bytes<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(ptr, len)
    }
}

unsafe fn text(ptr: *const u8, len: usize) -> Result<String, String> {
    String::from_utf8(bytes(ptr, len).to_vec()).map_err(|_| "expected UTF-8".to_string())
}

#[no_mangle]
pub extern "C" fn pptx_base_alloc(len: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(len.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// # Safety
/// `ptr` and `len` must come from one earlier `pptx_base_alloc` call.
#[no_mangle]
pub unsafe extern "C" fn pptx_base_dealloc(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
}

#[no_mangle]
pub extern "C" fn out_ptr() -> *const u8 {
    OUT.with(|o| o.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn out_len() -> u32 {
    OUT.with(|o| o.borrow().len() as u32)
}

fn open_bytes(b: Vec<u8>) -> Result<Vec<u8>, String> {
    let p = Pres::open(&b)?;
    PRES.with(|d| *d.borrow_mut() = Some(p));
    SOURCE.with(|s| *s.borrow_mut() = b);
    Ok(Vec::new())
}

/// Open a `.pptx`. On failure the open presentation stays as it was.
///
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn open_pptx(ptr: *const u8, len: usize) -> u32 {
    done(open_bytes(bytes(ptr, len).to_vec()))
}

/// Start a blank presentation.
#[no_mangle]
pub extern "C" fn new_pres() -> u32 {
    done(open_bytes(crate::template::blank()))
}

/// The view as JSON (see `view.rs`), with slides changed after `since`.
#[no_mangle]
pub extern "C" fn view(since: f64) -> u32 {
    let since = if since.is_finite() && since > 0.0 { since as u64 } else { 0 };
    done(with_pres(|p| Ok(p.view(since).into_bytes())))
}

/// Run an editor command (`cmd.rs`); returns `{ops, undo, sel}`.
///
/// # Safety
/// `ptr` must point to `len` bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn command(ptr: *const u8, len: usize) -> u32 {
    done(text(ptr, len).and_then(|t| {
        let j = Json::parse(&t)?;
        with_pres(|p| Ok(p.command(&j)?.json().into_bytes()))
    }))
}

/// Apply operations (a JSON array); returns the operations that undo them.
///
/// # Safety
/// `ptr` must point to `len` bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn apply(ptr: *const u8, len: usize) -> u32 {
    done(text(ptr, len).and_then(|t| {
        let ops = crate::ops::list_from_json(&t)?;
        with_pres(|p| Ok(crate::ops::list_to_json(&p.apply_all(&ops)?).into_bytes()))
    }))
}

/// Rebase for co-editing (`rebase.rs`): input `{"mine":[…],"theirs":[…]}`,
/// theirs ordered first; returns `{"mine":[…],"theirs":[…]}`.
///
/// # Safety
/// `ptr` must point to `len` bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn rebase_ops(ptr: *const u8, len: usize) -> u32 {
    use crate::ops::{list_to_json, Op};
    done(text(ptr, len).and_then(|t| {
        let j = crate::json::Json::parse(&t)?;
        let list = |k: &str| -> Result<Vec<Op>, String> { j.a(k)?.iter().map(Op::from_json).collect() };
        let (m, th) = crate::rebase::rebase(&list("mine")?, &list("theirs")?)?;
        Ok(format!("{{\"mine\":{},\"theirs\":{}}}", list_to_json(&m), list_to_json(&th)).into_bytes())
    }))
}

/// Operations that rebuild the presentation from the file it was opened from.
#[no_mangle]
pub extern "C" fn snapshot_ops() -> u32 {
    done(with_pres(|p| Ok(crate::ops::list_to_json(&p.snapshot_ops()).into_bytes())))
}

/// Mint slide and shape ids from this site's own range while co-editing.
#[no_mangle]
pub extern "C" fn set_site(site: u32) -> u32 {
    done(with_pres(|p| {
        p.set_site(site);
        Ok(Vec::new())
    }))
}

/// The presentation as a `.pptx`.
#[no_mangle]
pub extern "C" fn export_pptx() -> u32 {
    done(with_pres(|p| SOURCE.with(|s| p.export(&s.borrow()))))
}

/// A picture's bytes for a key from the view: its MIME type, a newline, then the bytes.
///
/// # Safety
/// `ptr` must point to `len` bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn image(ptr: *const u8, len: usize) -> u32 {
    done(text(ptr, len).and_then(|key| {
        with_pres(|p| {
            let (b, mime) = SOURCE.with(|s| p.image(&s.borrow(), &key)).ok_or("no such picture")?;
            let mut out = format!("{mime}\n").into_bytes();
            out.extend(b);
            Ok(out)
        })
    }))
}

/// Add a picture's bytes for `{"ext"}`; returns the id the `add_image` command takes.
///
/// # Safety
/// Each pointer must point to its length of readable bytes.
#[no_mangle]
pub unsafe extern "C" fn add_media(hptr: *const u8, hlen: usize, dptr: *const u8, dlen: usize) -> u32 {
    let data = bytes(dptr, dlen).to_vec();
    done(text(hptr, hlen).and_then(|t| {
        let j = Json::parse(&t)?;
        let ext = j.s("ext")?.to_ascii_lowercase();
        let ext = if ext == "jpg" { "jpeg".to_string() } else { ext };
        if !IMAGE_TYPES.iter().any(|(e, _)| *e == ext) {
            return Err("that picture type isn't supported".into());
        }
        if data.len() > MAX_FILE {
            return Err("the picture is larger than 25 MB".into());
        }
        with_pres(|p| {
            let taken = |id: &str| p.slides.iter().any(|s| s.rels.iter().any(|r| r.id == id)) || p.media.iter().any(|m| m.rid == id);
            let mut n = p.media.len() + 1;
            while taken(&format!("rIdPptxBaseImg{n}")) {
                n += 1;
            }
            let rid = format!("rIdPptxBaseImg{n}");
            p.media.push(Media { rid: rid.clone(), ext, bytes: data });
            Ok(rid.into_bytes())
        })
    }))
}

/// The plain text between `{"s","i","cell"?,"from":{p,o},"to":{p,o}}` in a shape.
///
/// # Safety
/// `ptr` must point to `len` bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn text_of(ptr: *const u8, len: usize) -> u32 {
    done(text(ptr, len).and_then(|t| {
        let j = Json::parse(&t)?;
        let pos = |k: &str| -> Result<(usize, usize), String> {
            let v = j.get(k).ok_or("expected from and to")?;
            Ok((v.u("p")? as usize, v.u("o")? as usize))
        };
        let cell = match j.get("cell").and_then(Json::arr) {
            Some([r, c]) => Some((r.num().unwrap_or(0.0) as usize, c.num().unwrap_or(0.0) as usize)),
            _ => None,
        };
        let (s, i) = (j.s("s")?.to_string(), j.u("i")? as usize);
        let (from, to) = (pos("from")?, pos("to")?);
        with_pres(|p| Ok(p.text_of(&s, i, cell, from, to)?.into_bytes()))
    }))
}
