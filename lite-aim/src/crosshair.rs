//! Static Primary crosshair. All dimensions are in game pixels.
pub const PALETTE: [[u8; 3]; 8] = [
    [255, 255, 255],
    [0, 255, 0],
    [127, 255, 0],
    [223, 255, 0],
    [255, 255, 0],
    [0, 255, 255],
    [255, 0, 255],
    [255, 0, 0],
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lines {
    pub enabled: bool,
    pub length: u8,
    pub vertical: u8,
    pub split: bool,
    pub width: u8,
    pub gap: u8,
    pub opacity: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crosshair {
    pub color: u8,
    pub rgb: [u8; 3],
    pub outline: bool,
    pub border: u8,
    pub outline_opacity: f32,
    pub dot: bool,
    pub size: u8,
    pub dot_opacity: f32,
    pub lines: [Lines; 2],
}

impl Default for Crosshair {
    fn default() -> Self {
        Self {
            color: 0,
            rgb: [255; 3],
            outline: true,
            border: 1,
            outline_opacity: 0.5,
            dot: false,
            size: 2,
            dot_opacity: 1.0,
            lines: [
                Lines {
                    enabled: true,
                    length: 6,
                    vertical: 6,
                    split: false,
                    width: 2,
                    gap: 3,
                    opacity: 0.8,
                },
                Lines {
                    enabled: true,
                    length: 2,
                    vertical: 2,
                    split: false,
                    width: 2,
                    gap: 10,
                    opacity: 0.35,
                },
            ],
        }
    }
}

fn number(value: &str, min: u8, max: u8) -> Option<u8> {
    let n = value.parse::<u8>().ok()?;
    (min..=max).contains(&n).then_some(n)
}
fn toggle(value: &str) -> Option<bool> {
    Some(number(value, 0, 1)? == 1)
}
fn opacity(value: &str) -> Option<f32> {
    let n = value.parse::<f32>().ok()?;
    (0.0..=1.0).contains(&n).then_some(n)
}
fn hex(value: &str) -> Option<[u8; 3]> {
    let s = value.strip_prefix('#').unwrap_or(value);
    if !matches!(s.len(), 6 | 8) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(&s[..6], 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

impl Crosshair {
    pub fn parse(code: &str) -> Option<Self> {
        if code.len() > 4096 {
            return None;
        }
        let mut fields = code.trim().trim_end_matches(';').split(';').map(str::trim);
        if fields.next()? != "0" {
            return None;
        }
        let mut result = Self::default();
        let mut section = "";
        let mut seen_primary = false;
        let mut has_color = false;
        let mut recognized = false;
        while let Some(key) = fields.next() {
            if matches!(key, "P" | "A" | "S") {
                if key == "P" {
                    if seen_primary {
                        return None;
                    }
                    seen_primary = true;
                }
                section = key;
                continue;
            }
            let value = fields.next()?;
            if value.is_empty() || key.is_empty() {
                return None;
            }
            if section.is_empty() {
                if !matches!(key, "s" | "c" | "p") {
                    return None;
                }
                toggle(value)?;
                continue;
            }
            if section != "P" {
                continue;
            }
            match key {
                "c" => result.color = number(value, 0, 8)?,
                "u" => {
                    result.rgb = hex(value)?;
                    has_color = true;
                }
                "h" => result.outline = toggle(value)?,
                "t" => result.border = number(value, 1, 6)?,
                "o" => result.outline_opacity = opacity(value)?,
                "d" => result.dot = toggle(value)?,
                "z" => result.size = number(value, 1, 6)?,
                "a" => result.dot_opacity = opacity(value)?,
                "b" | "f" | "s" | "m" => {
                    toggle(value)?;
                }
                _ if key.starts_with(['0', '1']) => {
                    let i = (key.as_bytes()[0] - b'0') as usize;
                    let line = &mut result.lines[i];
                    match &key[1..] {
                        "b" => line.enabled = toggle(value)?,
                        "a" => line.opacity = opacity(value)?,
                        "t" => line.width = number(value, 0, 10)?,
                        "l" => line.length = number(value, 0, 20)?,
                        "v" => line.vertical = number(value, 0, 20)?,
                        "g" => line.split = toggle(value)?,
                        "o" => line.gap = number(value, 0, 40)?,
                        "m" | "f" => {
                            toggle(value)?;
                        }
                        "s" | "e" => {
                            if !(0.0..=3.0).contains(&value.parse::<f32>().ok()?) {
                                return None;
                            }
                        }
                        _ => continue,
                    }
                }
                _ => continue,
            }
            recognized = true;
        }
        if (seen_primary && !recognized) || (result.color == 8 && !has_color) {
            return None;
        }
        Some(result)
    }

    pub fn color_rgb(&self) -> [u8; 3] {
        PALETTE
            .get(self.color as usize)
            .copied()
            .unwrap_or(self.rgb)
    }

    /// Export a standalone static Primary profile, without ADS or weapon spread.
    pub fn code(&self) -> String {
        use std::fmt::Write;
        let mut code = format!("0;P;c;{}", self.color);
        if self.color == 8 {
            let [r, g, b] = self.rgb;
            write!(code, ";u;{r:02X}{g:02X}{b:02X}FF;b;1").unwrap();
        }
        write!(
            code,
            ";h;{};t;{};o;{};d;{};a;{};z;{};f;0",
            self.outline as u8,
            self.border,
            self.outline_opacity,
            self.dot as u8,
            self.dot_opacity,
            self.size
        )
        .unwrap();
        for (i, l) in self.lines.iter().enumerate() {
            write!(
                code,
                ";{i}b;{};{i}t;{};{i}l;{};{i}v;{};{i}g;{};{i}o;{};{i}a;{};{i}m;0;{i}f;0",
                l.enabled as u8, l.width, l.length, l.vertical, l.split as u8, l.gap, l.opacity
            )
            .unwrap();
        }
        code
    }

    /// Emit rectangles about the origin, outlines first so they never cover the dot.
    pub fn paint(&self, mut rect: impl FnMut([f32; 4], [u8; 3], f32)) {
        let color = self.color_rgb();
        for outline in [true, false] {
            if outline && !self.outline {
                continue;
            }
            let pad = if outline { self.border as f32 } else { 0.0 };
            let mut part = |x: f32, y: f32, w: f32, h: f32, alpha: f32| {
                if w <= 0.0 || h <= 0.0 {
                    return;
                }
                let bounds = [x - pad, y - pad, w + 2.0 * pad, h + 2.0 * pad];
                if outline {
                    rect(bounds, [0; 3], self.outline_opacity);
                } else {
                    rect(bounds, color, alpha);
                }
            };
            for line in self.lines.iter().rev().filter(|l| l.enabled) {
                let w = line.width as f32;
                let mid = -(w / 2.0).ceil();
                let gap = line.gap as f32;
                let h = line.length as f32;
                let v = if line.split { line.vertical as f32 } else { h };
                part(-gap - h, mid, h, w, line.opacity);
                part(gap, mid, h, w, line.opacity);
                part(mid, -gap - v, w, v, line.opacity);
                part(mid, gap, w, v, line.opacity);
            }
            if self.dot {
                let w = self.size as f32;
                let mid = -(w / 2.0).ceil();
                part(mid, mid, w, w, self.dot_opacity);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_profile_without_ads_overrides() {
        let ch=Crosshair::parse(" 0;s;1;p;0;P;c;8;u;1Fa0ccFF;b;1;h;0;d;1;z;3;0g;1;0v;1;0l;4;0a;0.725;0f;0;1b;0;A;c;7;d;0;S;c;4;s;1.2; ").unwrap();
        assert_eq!(ch.color_rgb(), [31, 160, 204]);
        assert!(ch.dot && !ch.outline && !ch.lines[1].enabled);
        assert_eq!(ch.lines[0].opacity, 0.725);
        assert_eq!(Crosshair::parse(&ch.code()), Some(ch));
        let mut parts = Vec::new();
        ch.paint(|r, _, _| parts.push(r));
        assert_eq!(parts.len(), 5);
        assert_eq!(parts[0], [-7., -1., 4., 2.]);
        assert_eq!(parts[2], [-1., -4., 2., 1.]);
        assert_eq!(parts[4][2], 3.);
    }

    #[test]
    fn omitted_values_and_linked_lengths() {
        assert_eq!(Crosshair::parse("0"), Some(Crosshair::default()));
        let ch = Crosshair::parse("0;P;c;5;h;0;0l;4;0o;2;0a;1;0f;0;1b;0").unwrap();
        let mut parts = Vec::new();
        ch.paint(|r, c, a| {
            assert_eq!(c, [0, 255, 255]);
            assert_eq!(a, 1.);
            parts.push(r);
        });
        assert_eq!(
            parts,
            vec![
                [-6., -1., 4., 2.],
                [2., -1., 4., 2.],
                [-1., -6., 2., 4.],
                [-1., 2., 2., 4.]
            ]
        );
    }

    #[test]
    fn dot_and_outline_only() {
        let ch = Crosshair::parse("0;P;c;1;d;1;t;2;0b;0;1b;0").unwrap();
        let mut parts = Vec::new();
        ch.paint(|r, c, a| parts.push((r, c, a)));
        assert_eq!(
            parts,
            vec![
                ([-3., -3., 6., 6.], [0; 3], 0.5),
                ([-1., -1., 2., 2.], [0, 255, 0], 1.)
            ]
        );
    }

    #[test]
    fn malformed_clipboard_is_rejected() {
        for s in [
            "",
            "1;P;c;1",
            "0;P",
            "0;P;d",
            "0;P;c;9",
            "0;P;u;é12345",
            "0;P;c;8",
            "0;P;h;2",
            "0;P;1a;NaN",
            "0;P;0l;255",
            "0;P;0b;1;d",
            "0;P;zzz;abc",
            "0;P;o;-1",
        ] {
            assert!(Crosshair::parse(s).is_none(), "{s}");
        }
    }
}
