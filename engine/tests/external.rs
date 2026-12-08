//! Opt-in: run every `.pptx` in a folder through the engine and report what
//! happened to each, without stopping at the first problem.
//!
//!     PPTX_BASE_FILES=<folder> cargo test --release --test external -- --ignored --nocapture
//!
//! Each file must either be refused with an error or: open, show, export
//! unedited byte-identical, keep an edit through export and reopening, and
//! export byte-identical again once the edit is undone. A panic or a file
//! taking longer than `LIMIT` fails the run, as does any other problem; a
//! refusal doesn't (real-world collections include deliberately broken files).
//! With `PPTX_BASE_EXPORT_DIR` set, files that change on save are written
//! there (named by input size) for comparing with the original.

use pptx_base_engine::json::Json;
use pptx_base_engine::pres::Pres;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const VAR: &str = "PPTX_BASE_FILES";
const EXPORT_VAR: &str = "PPTX_BASE_EXPORT_DIR";
const EXT: &str = "pptx";
const LIMIT: Duration = Duration::from_secs(60);
const MARK: &str = "pptx-base check";

/// What happened to one file: `Ok(note)` or `Err((outcome, detail))`.
type Checked = Result<String, (&'static str, String)>;

fn check(src: &[u8]) -> Checked {
    let mut p = Pres::open(src).map_err(|e| ("refused", e))?;
    Json::parse(&p.view(0)).map_err(|e| ("bad-view", e))?;
    let out = p.export(src).map_err(|e| ("export-error", e))?;
    if out != src {
        keep(src, &out);
        return Err(("changed-on-save", format!("{} bytes in, {} out", src.len(), out.len())));
    }
    let Some(s) = p.slides.first().map(|s| s.id.clone()) else { return Ok("no slides".into()) };
    let notes = format!(r#"{{"cmd":"notes","s":"{s}","text":"{MARK}"}}"#);
    let done = p.command(&Json::parse(&notes).unwrap()).map_err(|e| ("edit-refused", e))?;
    let edited = p.export(src).map_err(|e| ("edit-lost", format!("export: {e}")))?;
    let back = Pres::open(&edited).map_err(|e| ("edit-lost", format!("reopen: {e}")))?;
    if !back.view(0).contains(MARK) {
        return Err(("edit-lost", "the notes edit isn't in the reopened file".into()));
    }
    p.apply_all(&done.undo).map_err(|e| ("undo-failed", e))?;
    if p.export(src).map_err(|e| ("undo-failed", e))? != src {
        return Err(("changed-after-undo", String::new()));
    }
    Ok(String::new())
}

#[test]
#[ignore]
fn files_in_a_folder() {
    let dir = std::env::var(VAR).unwrap_or_else(|_| panic!("set {VAR} to a folder of .{EXT} files"));
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case(EXT)))
        .collect();
    paths.sort();
    // Panics are reported per file below; the default hook would print each one twice.
    std::panic::set_hook(Box::new(|_| {}));
    let mut outcomes: std::collections::BTreeMap<&str, usize> = Default::default();
    let mut bad = 0;
    for path in &paths {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let src = std::fs::read(path).unwrap();
        let (tx, rx) = mpsc::channel();
        let started = Instant::now();
        let worker = std::thread::spawn(move || {
            let r = std::panic::catch_unwind(|| check(&src)).unwrap_or_else(|p| {
                let msg = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()));
                Err(("panic", msg.unwrap_or_default()))
            });
            let _ = tx.send(r);
        });
        let r = rx.recv_timeout(LIMIT).unwrap_or(Err(("hang", format!("over {}s", LIMIT.as_secs()))));
        if !matches!(r, Err(("hang", _))) {
            let _ = worker.join();
        }
        let ms = started.elapsed().as_millis();
        let (outcome, detail) = match r {
            Ok(note) => ("ok", note),
            Err(e) => e,
        };
        *outcomes.entry(outcome).or_default() += 1;
        if outcome != "ok" && outcome != "refused" {
            bad += 1;
        }
        let detail: String = detail.chars().take(160).collect();
        println!("{outcome:16} {ms:>6}ms  {name}  {detail}");
    }
    let _ = std::panic::take_hook();
    println!("\n{} files: {outcomes:?}", paths.len());
    assert_eq!(bad, 0, "{bad} files had problems other than being refused");
}

/// With `<VAR>`'s sibling `*_EXPORT_DIR` set, keep a file that changed on save for comparing.
fn keep(src: &[u8], out: &[u8]) {
    if let Ok(dir) = std::env::var(EXPORT_VAR) {
        let _ = std::fs::write(std::path::Path::new(&dir).join(format!("{}.{EXT}", src.len())), out);
    }
}
