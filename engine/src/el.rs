//! Editing one element's XML in place: setting attributes on its start tag
//! and children in the schema's order, keeping everything else as written.
//!
//! DrawingML fixes the order of children (`a:rPr` wants `a:ln`, then a fill,
//! then effects, then `a:latin`…) and files carry many we don't interpret.
//! Replacing only the children we set, and inserting new ones where the
//! schema puts them, keeps the rest intact and the result valid.

use crate::xml::{esc_attr, local, parse, splice, Node};

/// The element's start tag rebuilt with `name` set to `value` (or removed
/// for `None`). Other attributes keep their order; values are re-escaped.
pub fn set_attr(xml: &str, name: &str, value: Option<&str>) -> Result<String, String> {
    let root = parse(xml)?;
    let mut attrs = root.attrs.clone();
    match (attrs.iter().position(|(k, _)| k == name), value) {
        (Some(i), Some(v)) => attrs[i].1 = v.to_string(),
        (Some(i), None) => {
            attrs.remove(i);
        }
        (None, Some(v)) => attrs.push((name.to_string(), v.to_string())),
        (None, None) => return Ok(xml.to_string()),
    }
    let mut tag = format!("<{}", root.name);
    for (k, v) in &attrs {
        tag.push_str(&format!(" {k}=\"{}\"", esc_attr(v)));
    }
    tag.push_str(if root.empty() { "/>" } else { ">" });
    Ok(splice(xml, vec![(root.start, root.open_end, tag)]))
}

/// Set several attributes at once.
pub fn set_attrs(xml: &str, set: &[(&str, Option<&str>)]) -> Result<String, String> {
    let mut out = xml.to_string();
    for (k, v) in set {
        out = set_attr(&out, k, *v)?;
    }
    Ok(out)
}

/// Replace the children whose local names are in `remove` with `new`
/// (or just remove them), placing `new` by `order` (local names in schema
/// order; a child not in the list counts as coming last).
pub fn set_child(xml: &str, order: &[&str], remove: &[&str], new: Option<&str>) -> Result<String, String> {
    let root = parse(xml)?;
    let rank = |n: &str| order.iter().position(|o| *o == n).unwrap_or(order.len());
    let mut edits = Vec::new();
    for c in &root.children {
        if remove.contains(&c.local()) {
            edits.push((c.start, c.end, String::new()));
        }
    }
    if let Some(new) = new {
        let new_local = parse(new).map(|n| n.local().to_string())?;
        let r = rank(&new_local);
        let at = root.children.iter().filter(|c| !remove.contains(&c.local())).find(|c| rank(c.local()) > r).map(|c| c.start);
        if root.empty() {
            // `<a:rPr b="1"/>` → `<a:rPr b="1">new</a:rPr>`
            let open = &xml[root.start..root.end - 2];
            let tag = format!("{}>{new}</{}>", open.trim_end(), root.name);
            return Ok(splice(xml, vec![(root.start, root.end, tag)]));
        }
        edits.push((at.unwrap_or(root.close_start), at.unwrap_or(root.close_start), new.to_string()));
    }
    Ok(splice(xml, edits))
}

/// The first child with this local name, as XML.
pub fn child_xml<'a>(xml: &'a str, root: &Node, name: &str) -> Option<&'a str> {
    root.child(name).map(|c| c.xml(xml))
}

/// The element renamed (start and end tags), keeping attributes and content:
/// `a:endParaRPr` → `a:rPr`.
pub fn rename(xml: &str, new_local: &str) -> Result<String, String> {
    let root = parse(xml)?;
    let prefix = crate::xml::prefix(&root.name);
    let qname = if prefix.is_empty() { new_local.to_string() } else { format!("{prefix}:{new_local}") };
    let mut edits = vec![(root.start + 1, root.start + 1 + root.name.len(), qname.clone())];
    if !root.empty() {
        edits.push((root.close_start, root.end, format!("</{qname}>")));
    }
    Ok(splice(xml, edits))
}

/// An element's attribute by local name, parsed.
pub fn attr_num(n: &Node, name: &str) -> Option<f64> {
    n.attr(name).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite())
}

/// Whether an XML boolean attribute is set (`"1"` or `"true"`).
pub fn attr_bool(n: &Node, name: &str) -> Option<bool> {
    n.attr(name).map(|v| v == "1" || v == "true")
}

/// The local name of `qname` (re-exported for callers that only import `el`).
pub fn lname(qname: &str) -> &str {
    local(qname)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RPR: &[&str] = &["ln", "noFill", "solidFill", "effectLst", "highlight", "latin", "ea", "cs"];

    #[test]
    fn attributes_change_on_the_start_tag_only() {
        let x = r#"<a:rPr lang="en-GB" dirty="0"><a:latin typeface="X"/></a:rPr>"#;
        assert_eq!(set_attr(x, "b", Some("1")).unwrap(), r#"<a:rPr lang="en-GB" dirty="0" b="1"><a:latin typeface="X"/></a:rPr>"#);
        assert_eq!(set_attr(x, "dirty", None).unwrap(), r#"<a:rPr lang="en-GB"><a:latin typeface="X"/></a:rPr>"#);
        assert_eq!(set_attr("<a:pPr/>", "algn", Some("ctr")).unwrap(), r#"<a:pPr algn="ctr"/>"#);
    }

    #[test]
    fn children_go_in_schema_order() {
        let x = r#"<a:rPr lang="en-GB"><a:ln/><a:latin typeface="X"/></a:rPr>"#;
        let fill = r#"<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill>"#;
        assert_eq!(set_child(x, RPR, &["solidFill", "noFill"], Some(fill)).unwrap(), format!(r#"<a:rPr lang="en-GB"><a:ln/>{fill}<a:latin typeface="X"/></a:rPr>"#));
        assert_eq!(set_child(r#"<a:rPr b="1"/>"#, RPR, &[], Some("<a:latin typeface=\"Y\"/>")).unwrap(), r#"<a:rPr b="1"><a:latin typeface="Y"/></a:rPr>"#);
        assert_eq!(set_child(x, RPR, &["latin"], None).unwrap(), r#"<a:rPr lang="en-GB"><a:ln/></a:rPr>"#);
    }

    #[test]
    fn renames_keep_content() {
        assert_eq!(rename(r#"<a:endParaRPr lang="en" sz="1800"/>"#, "rPr").unwrap(), r#"<a:rPr lang="en" sz="1800"/>"#);
        assert_eq!(rename("<a:x><a:y/></a:x>", "z").unwrap(), "<a:z><a:y/></a:z>");
    }
}
