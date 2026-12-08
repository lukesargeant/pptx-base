//! Rebasing: moving one person's operations past someone else's that the
//! session ordered first, so every copy of a shared presentation ends up the
//! same (docs/collaboration.md). `rebase(mine, theirs)` returns mine as they
//! apply after theirs, and theirs as they apply after mine:
//!
//! ```text
//! apply(theirs) then apply(mine')  ==  apply(mine) then apply(theirs')
//! ```
//!
//! A shape is the unit: two edits to one shape at once, the later in the
//! session's order wins (as a whole shape, text and all). Shapes are a list
//! per slide, so inserts and deletes shift each other's indices; slides are
//! placed after a slide's id. Removing a slide wins over edits on it.

use crate::ops::Op;

/// Mine after theirs (which the session ordered first), and theirs after mine.
pub fn rebase(mine: &[Op], theirs: &[Op]) -> Result<(Vec<Op>, Vec<Op>), String> {
    if mine.iter().chain(theirs).any(Op::snapshot_only) {
        return Err("snapshots aren't rebased".into());
    }
    let mut m = mine.to_vec();
    let mut t_out = Vec::new();
    for t in theirs {
        let (m2, t2) = list_over_one(&m, t, false)?;
        m = m2;
        t_out.extend(t2);
    }
    Ok((m, t_out))
}

/// `xs` after `y`, and `y` after `xs`.
fn list_over_one(xs: &[Op], y: &Op, xs_first: bool) -> Result<(Vec<Op>, Vec<Op>), String> {
    let mut ys = vec![y.clone()];
    let mut xs_out = Vec::new();
    for x in xs {
        let (x2, ys2) = if ys.len() == 1 { (over(x, &ys[0], xs_first)?, over(&ys[0], x, !xs_first)?) } else { one_over_list(x, &ys, xs_first)? };
        xs_out.extend(x2);
        ys = ys2;
    }
    Ok((xs_out, ys))
}

/// `x` after `ys`, and `ys` after `x`.
fn one_over_list(x: &Op, ys: &[Op], x_first: bool) -> Result<(Vec<Op>, Vec<Op>), String> {
    let mut xs = vec![x.clone()];
    let mut ys_out = Vec::new();
    for y in ys {
        let (xs2, y2) = list_over_one(&xs, y, x_first)?;
        xs = xs2;
        ys_out.extend(y2);
    }
    Ok((xs, ys_out))
}

/// The slide an operation edits inside, if it's one of those.
fn on_slide(op: &Op) -> Option<&String> {
    match op {
        Op::Shape { s, .. } | Op::Shapes { s, .. } | Op::Notes { s, .. } => Some(s),
        _ => None,
    }
}

/// Whether `y` removes slide `s`.
fn removes(y: &Op, s: &str) -> bool {
    matches!(y, Op::Slides { del, .. } if del.iter().any(|d| d == s))
}

/// Where an anchor (`after`) is once `y` has happened. `places`: the
/// operation puts slides there (else the anchor only says where removed
/// slides were, and slides `y` puts right after it come before them).
fn anchor_over(after: &Option<String>, y: &Op, x_first: bool, places: bool) -> Option<String> {
    match y {
        Op::Slides { after: a2, del, ins } => {
            let last = ins.last().map(|s| s.id.clone());
            match after {
                // Its anchor went: where the removed slides were.
                Some(a) if del.contains(a) => last.or_else(|| a2.clone()),
                // Both put slides in one place: the earlier in order goes first.
                _ if after == a2 && (!x_first || !places) && last.is_some() => last,
                _ => after.clone(),
            }
        }
        Op::Move { s, after: a2, was } => {
            if after.as_ref() == Some(s) {
                // After a slide that moved away: where it was. If it went back to
                // that same place, it lands before what was put after it there.
                if was == a2 {
                    Some(s.clone())
                } else {
                    was.clone()
                }
            } else if after == a2 && (!x_first || !places) {
                Some(s.clone())
            } else {
                after.clone()
            }
        }
        _ => after.clone(),
    }
}

/// `x` after `y`. `x_first`: the session ordered `x` before `y`.
fn over(x: &Op, y: &Op, x_first: bool) -> Result<Vec<Op>, String> {
    if let Some(s) = on_slide(x) {
        if removes(y, s) {
            return Ok(vec![]);
        }
    }
    Ok(match x {
        Op::Shape { s, i, xml } => match y {
            Op::Shape { s: s2, i: i2, .. } if s2 == s && i2 == i => {
                if x_first {
                    vec![]
                } else {
                    vec![x.clone()]
                }
            }
            Op::Shapes { s: s2, at, del, ins } if s2 == s => {
                if *i < *at {
                    vec![x.clone()]
                } else if *i < at + del {
                    vec![]
                } else {
                    vec![Op::Shape { s: s.clone(), i: i - del + ins.len(), xml: xml.clone() }]
                }
            }
            _ => vec![x.clone()],
        },
        Op::Shapes { s, at, del, ins } => match y {
            Op::Shapes { s: s2, at: ya, del: yd, ins: yi } if s2 == s => splice_over(s, *at, *del, ins, *ya, *yd, yi.len(), x_first),
            _ => vec![x.clone()],
        },
        Op::Notes { s, .. } => match y {
            Op::Notes { s: s2, .. } if s2 == s && x_first => vec![],
            _ => vec![x.clone()],
        },
        Op::Size { .. } => match y {
            Op::Size { .. } if x_first => vec![],
            _ => vec![x.clone()],
        },
        Op::Slides { after, del, ins } => {
            let mut del: Vec<String> = del.clone();
            if let Op::Slides { del: d2, .. } = y {
                del.retain(|d| !d2.contains(d));
            }
            let after = match y {
                // A slide I remove moved: the removal is where it went.
                Op::Move { s: moved, after: a2, .. } if ins.is_empty() && del.contains(moved) => a2.clone(),
                _ => anchor_over(after, y, x_first, !ins.is_empty()),
            };
            if del.is_empty() && ins.is_empty() {
                vec![]
            } else {
                vec![Op::Slides { after, del, ins: ins.clone() }]
            }
        }
        Op::Move { s, after, was } => {
            if removes(y, s) {
                return Ok(vec![]);
            }
            if let Op::Move { s: s2, after: a2, .. } = y {
                if s2 == s {
                    // Both moved one slide: the later in order stands, and moves
                    // it from where the earlier put it.
                    return Ok(if x_first { vec![] } else { vec![Op::Move { s: s.clone(), after: after.clone(), was: a2.clone() }] });
                }
            }
            let after = anchor_over(after, y, x_first, true);
            if after.as_ref() == Some(s) {
                // It would follow itself: it's already where it was going.
                return Ok(vec![]);
            }
            // Where it was is an anchor too: slides put right after it now come
            // before that place.
            let was = anchor_over(was, y, x_first, false);
            vec![Op::Move { s: s.clone(), after, was }]
        }
        Op::Deck { .. } => return Err("snapshots aren't rebased".into()),
    })
}

/// A splice of slide `s`'s shapes (`at`, `del`, `ins`) after another splice
/// (`ya`, `yd`, `yi` inserted), as splices to apply in order. What `y`
/// deleted is gone; what it inserted inside my range survives.
#[allow(clippy::too_many_arguments)]
fn splice_over(s: &str, xa: usize, xd: usize, xins: &[String], ya: usize, yd: usize, yi: usize, x_first: bool) -> Vec<Op> {
    let xe = xa + xd;
    let left = if xa < ya { xe.min(ya) - xa } else { 0 };
    let r0 = xa.max(ya + yd);
    let right = xe.saturating_sub(r0);
    let at = if xa < ya {
        xa
    } else if xa == ya {
        if x_first {
            ya
        } else {
            ya + yi
        }
    } else if xa < ya + yd {
        ya + yi
    } else {
        xa - yd + yi
    };
    let mut out = Vec::new();
    if right > 0 {
        out.push(Op::Shapes { s: s.to_string(), at: r0 - yd + yi, del: right, ins: vec![] });
    }
    if left > 0 || !xins.is_empty() {
        out.push(Op::Shapes { s: s.to_string(), at, del: left, ins: xins.to_vec() });
    }
    out
}
