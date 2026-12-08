//! DrawingML colours: the theme's colour scheme, the master's colour map
//! (`bg1` → `lt1`), and colour elements with their modifiers (`lumMod`,
//! `tint`, `alpha`…) resolved to RGB the editor can draw.

use crate::xml::Node;

/// A resolved colour: six hex digits and an opacity from 0 to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Rgba {
    pub hex: String,
    pub a: f64,
}

impl Rgba {
    pub fn new(r: f64, g: f64, b: f64, a: f64) -> Self {
        let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        Rgba { hex: format!("{:02X}{:02X}{:02X}", c(r), c(g), c(b)), a: a.clamp(0.0, 1.0) }
    }

    fn rgb(&self) -> (f64, f64, f64) {
        let v = |i: usize| u8::from_str_radix(&self.hex[i..i + 2], 16).unwrap_or(0) as f64 / 255.0;
        (v(0), v(2), v(4))
    }
}

/// Six hex digits, the only form colours leave the engine in.
pub fn hex6(v: &str) -> Option<String> {
    (v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit())).then(|| v.to_ascii_uppercase())
}

/// The theme's colours by scheme name (`dk1`, `accent1`, `hlink`…).
#[derive(Debug, Clone, Default)]
pub struct Scheme(pub Vec<(String, String)>);

impl Scheme {
    pub fn read(clr_scheme: &Node) -> Scheme {
        let mut out = Vec::new();
        for c in &clr_scheme.children {
            let hex = c.children.iter().find_map(|v| match v.local() {
                "srgbClr" => v.attr("val").and_then(hex6),
                "sysClr" => v.attr("lastClr").and_then(hex6).or_else(|| Some(if v.attr("val") == Some("window") { "FFFFFF".into() } else { "000000".into() })),
                _ => None,
            });
            if let Some(h) = hex {
                out.push((c.local().to_string(), h));
            }
        }
        Scheme(out)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

/// The colour map from a master's `p:clrMap` (or an override): `bg1` → `lt1`.
#[derive(Debug, Clone)]
pub struct ClrMap(pub Vec<(String, String)>);

impl Default for ClrMap {
    fn default() -> Self {
        let pairs = [("bg1", "lt1"), ("tx1", "dk1"), ("bg2", "lt2"), ("tx2", "dk2")];
        ClrMap(pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect())
    }
}

impl ClrMap {
    pub fn read(n: &Node) -> ClrMap {
        ClrMap(n.attrs.iter().map(|(k, v)| (crate::xml::local(k).to_string(), v.clone())).collect())
    }

    fn map<'a>(&'a self, name: &'a str) -> &'a str {
        self.0.iter().find(|(k, _)| k == name).map_or(name, |(_, v)| v.as_str())
    }
}

/// What colour elements are resolved against.
pub struct Ctx<'a> {
    pub scheme: &'a Scheme,
    pub map: &'a ClrMap,
    /// The colour `phClr` stands for, inside theme styles.
    pub ph: Option<Rgba>,
}

const PRESET: &[(&str, &str)] = &[
    ("black", "000000"),
    ("white", "FFFFFF"),
    ("red", "FF0000"),
    ("green", "008000"),
    ("lime", "00FF00"),
    ("blue", "0000FF"),
    ("yellow", "FFFF00"),
    ("cyan", "00FFFF"),
    ("magenta", "FF00FF"),
    ("gray", "808080"),
    ("grey", "808080"),
    ("silver", "C0C0C0"),
    ("orange", "FFA500"),
    ("purple", "800080"),
    ("navy", "000080"),
    ("maroon", "800000"),
    ("teal", "008080"),
    ("olive", "808000"),
    ("darkGray", "A9A9A9"),
    ("lightGray", "D3D3D3"),
];

impl Ctx<'_> {
    /// A colour element (`a:srgbClr`, `a:schemeClr`…) with its modifiers applied.
    pub fn color(&self, n: &Node) -> Option<Rgba> {
        let base = match n.local() {
            "srgbClr" => n.attr("val").and_then(hex6),
            "schemeClr" => match n.attr("val")? {
                "phClr" => self.ph.as_ref().map(|c| c.hex.clone()),
                v => self.scheme.get(self.map.map(v)).map(str::to_string),
            },
            "sysClr" => n.attr("lastClr").and_then(hex6).or_else(|| Some(if n.attr("val") == Some("window") { "FFFFFF".into() } else { "000000".into() })),
            "prstClr" => PRESET.iter().find(|(k, _)| Some(*k) == n.attr("val")).map(|(_, v)| v.to_string()),
            "scrgbClr" => {
                let p = |k: &str| crate::el::attr_num(n, k).unwrap_or(0.0) / 100_000.0;
                Some(Rgba::new(p("r").powf(1.0 / 2.2), p("g").powf(1.0 / 2.2), p("b").powf(1.0 / 2.2), 1.0).hex)
            }
            "hslClr" => {
                let p = |k: &str| crate::el::attr_num(n, k).unwrap_or(0.0);
                let (r, g, b) = hsl_to_rgb(p("hue") / 21_600_000.0, p("sat") / 100_000.0, p("lum") / 100_000.0);
                Some(Rgba::new(r, g, b, 1.0).hex)
            }
            _ => None,
        }?;
        let mut c = Rgba { hex: base, a: 1.0 };
        for m in &n.children {
            let v = crate::el::attr_num(m, "val").unwrap_or(0.0) / 100_000.0;
            let (r, g, b) = c.rgb();
            c = match m.local() {
                "alpha" => Rgba { a: v, ..c },
                "alphaMod" => Rgba { a: c.a * v, ..c },
                "lumMod" | "lumOff" | "satMod" => {
                    let (h, mut s, mut l) = rgb_to_hsl(r, g, b);
                    match m.local() {
                        "lumMod" => l *= v,
                        "lumOff" => l += v,
                        _ => s *= v,
                    }
                    s = s.clamp(0.0, 1.0);
                    l = l.clamp(0.0, 1.0);
                    let (r, g, b) = hsl_to_rgb(h, s, l);
                    Rgba::new(r, g, b, c.a)
                }
                "tint" => Rgba::new(r + (1.0 - r) * (1.0 - v), g + (1.0 - g) * (1.0 - v), b + (1.0 - b) * (1.0 - v), c.a),
                "shade" => Rgba::new(r * v, g * v, b * v, c.a),
                _ => c,
            };
        }
        Some(c)
    }

    /// The colour of the first colour element among `n`'s children.
    pub fn first(&self, n: &Node) -> Option<Rgba> {
        n.children.iter().find_map(|c| self.color(c))
    }
}

fn rgb_to_hsl(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if max == min {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (f64, f64, f64) {
    if s == 0.0 {
        return (l, l, l);
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |mut t: f64| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    (f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::parse;

    #[test]
    fn scheme_colours_go_through_the_map_and_modifiers() {
        let scheme = Scheme(vec![("dk1".into(), "000000".into()), ("lt1".into(), "FFFFFF".into()), ("accent1".into(), "4472C4".into())]);
        let map = ClrMap::default();
        let ctx = Ctx { scheme: &scheme, map: &map, ph: None };
        let c = |x: &str| ctx.color(&parse(x).unwrap()).unwrap();
        assert_eq!(c(r#"<a:schemeClr val="tx1"/>"#).hex, "000000");
        assert_eq!(c(r#"<a:schemeClr val="bg1"/>"#).hex, "FFFFFF");
        // White at 85% luminance is the light grey Office calls "Background 1, darker 15%".
        assert_eq!(c(r#"<a:schemeClr val="bg1"><a:lumMod val="85000"/></a:schemeClr>"#).hex, "D9D9D9");
        assert_eq!(c(r#"<a:srgbClr val="ff0000"><a:alpha val="50000"/></a:srgbClr>"#), Rgba { hex: "FF0000".into(), a: 0.5 });
        assert_eq!(c(r#"<a:prstClr val="white"/>"#).hex, "FFFFFF");
        assert!(ctx.color(&parse(r#"<a:srgbClr val="url(x)"/>"#).unwrap()).is_none());
    }
}
