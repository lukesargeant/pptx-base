//! Co-editing: two people edit the same presentation at once, the session
//! puts one person's edits first, and every copy must end up the same. For
//! each seed, A and B make random edits from the same start; the session
//! applies B's then A's rebased over them, A's copy applies its own then B's
//! rebased over them, and B's copy applies A's as the session ordered them.

mod common;
use common::*;
use pptx_base_engine::json::Json;
use pptx_base_engine::ops::{list_to_json, Op};
use pptx_base_engine::pres::Pres;
use pptx_base_engine::rebase::rebase;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
}

fn open(src: &[u8], site: u32) -> Pres {
    let mut p = Pres::open(src).unwrap();
    p.set_site(site);
    p
}

/// One random editing command, as JSON.
fn random_command(p: &Pres, rng: &mut Rng) -> String {
    let k = rng.below(p.slides.len());
    let s = p.slides[k].id.clone();
    let n = shapes(p, k).len();
    let i = rng.below(n.max(1));
    let other = p.slides[rng.below(p.slides.len())].id.clone();
    match rng.below(13) {
        0..=2 => format!(r#"{{"cmd":"insert","s":"{s}","i":{i},"from":{{"p":0,"o":0}},"to":{{"p":0,"o":0}},"text":"{}"}}"#, ["x", "Hello ", "ab"][rng.below(3)]),
        3 => format!(r#"{{"cmd":"xfrm","s":"{s}","items":[{{"i":{i},"x":{},"y":10,"w":100,"h":50}}]}}"#, 5 + rng.below(200)),
        4 => format!(r#"{{"cmd":"add_shape","s":"{s}","kind":"rect","x":10,"y":10,"w":50,"h":40}}"#),
        5 => format!(r#"{{"cmd":"del_shapes","s":"{s}","i":[{i}]}}"#),
        6 => format!(r#"{{"cmd":"dup_shapes","s":"{s}","i":[{i}]}}"#),
        7 => format!(r#"{{"cmd":"order","s":"{s}","i":{i},"to":"{}"}}"#, ["front", "back", "forward", "backward"][rng.below(4)]),
        8 => format!(r#"{{"cmd":"add_slide","at":{}}}"#, rng.below(p.slides.len() + 1)),
        9 => format!(r#"{{"cmd":"dup_slide","s":"{s}"}}"#),
        10 => format!(r#"{{"cmd":"del_slide","s":"{s}"}}"#),
        11 => format!(r#"{{"cmd":"move_slide","s":"{s}","to":{}}}"#, rng.below(p.slides.len())),
        _ => format!(r#"{{"cmd":"notes","s":"{other}","text":"{}"}}"#, ["Remember", "", "Two"][rng.below(3)]),
    }
}

fn edits(p: &mut Pres, rng: &mut Rng, count: usize) -> Vec<Op> {
    let mut ops = Vec::new();
    for _ in 0..count {
        let c = random_command(p, rng);
        // Commands that don't apply here (a shape without text, say) are skipped.
        if let Ok(done) = p.command(&Json::parse(&c).unwrap()) {
            ops.extend(done.ops);
        }
    }
    ops
}

/// Operations without their XML, for reading a failure.
fn brief(ops: &[Op]) -> String {
    let b: Vec<String> = ops
        .iter()
        .map(|o| match o {
            Op::Shape { s, i, .. } => format!("shape {s}#{i}"),
            Op::Shapes { s, at, del, ins } => format!("shapes {s} at {at} del {del} ins {}", ins.len()),
            Op::Slides { after, del, ins } => format!("slides after {after:?} del {del:?} ins {:?}", ins.iter().map(|x| &x.id).collect::<Vec<_>>()),
            Op::Move { s, after, was } => format!("move {s} after {after:?} was {was:?}"),
            Op::Notes { s, .. } => format!("notes {s}"),
            other => format!("{other:?}").chars().take(40).collect(),
        })
        .collect();
    b.join(" | ")
}

fn order(p: &Pres) -> String {
    p.slides.iter().map(|s| s.id.clone()).collect::<Vec<_>>().join(",")
}

fn state(p: &Pres) -> String {
    list_to_json(&p.snapshot_ops())
}

fn run(src: &[u8], seed: u64, count: usize) -> Result<(), String> {
    let mut rng = Rng(seed);
    let mut a = open(src, 1);
    let mut b = open(src, 2);
    let mut server = open(src, 0);
    let ours = edits(&mut a, &mut rng, count);
    let theirs = edits(&mut b, &mut rng, count);
    server.apply_all(&theirs).map_err(|e| format!("server, theirs: {e}"))?;
    let (ours_late, _) = rebase(&ours, &theirs).map_err(|e| format!("rebase: {e}"))?;
    server.apply_all(&ours_late).map_err(|e| format!("server, ours rebased: {e}\nours: {}\ntheirs: {}\nours': {}", brief(&ours), brief(&theirs), brief(&ours_late)))?;
    let (_, theirs_late) = rebase(&ours, &theirs).map_err(|e| format!("rebase: {e}"))?;
    a.apply_all(&theirs_late).map_err(|e| format!("A, theirs rebased: {e}\nours: {}\ntheirs: {}\ntheirs': {}", brief(&ours), brief(&theirs), brief(&theirs_late)))?;
    b.apply_all(&ours_late).map_err(|e| format!("B: {e}"))?;
    let s = state(&server);
    if state(&a) != s {
        return Err(format!("A differs from the session\nours: {}\ntheirs: {}\nours': {}\ntheirs': {}\nA: {}\nserver: {}", brief(&ours), brief(&theirs), brief(&ours_late), brief(&theirs_late), order(&a), order(&server)));
    }
    if state(&b) != s {
        return Err("B differs from the session".into());
    }
    Ok(())
}

#[test]
fn random_concurrent_edits_converge() {
    let src = fixture("rich.pptx");
    let seeds: u64 = std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(600);
    let maxn: u64 = std::env::var("MAXN").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    let only: Option<u64> = std::env::var("SEED").ok().and_then(|s| s.parse().ok());
    let mut failures = Vec::new();
    for seed in 0..seeds {
        if only.is_some_and(|o| o != seed) {
            continue;
        }
        let count = 1 + (seed % maxn) as usize;
        if let Err(e) = run(&src, seed, count) {
            failures.push(format!("seed {seed} ({count} edits each): {e}"));
        }
    }
    if std::env::var("LIST").is_ok() {
        for f in &failures {
            eprintln!("{}", f.lines().next().unwrap_or(""));
        }
    }
    assert!(failures.is_empty(), "{} diverged; first:\n{}", failures.len(), failures[0]);
}
