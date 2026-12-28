//! Colors.

use crate::token::{Token, components, function, split_commas, trim};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Color = Color::rgba(0, 0, 0, 0);
    pub const BLACK: Color = Color::rgb(0, 0, 0);
    pub const WHITE: Color = Color::rgb(255, 255, 255);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    fn from_unit(r: f32, g: f32, b: f32, a: f32) -> Self {
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        Self { r: byte(r), g: byte(g), b: byte(b), a: byte(a) }
    }

    fn from_hex(text: &str) -> Option<Self> {
        if !text.is_ascii() {
            return None;
        }
        let nibble = |i: usize| u8::from_str_radix(&text[i..=i], 16).ok();
        let byte = |i: usize| u8::from_str_radix(&text[i..i + 2], 16).ok();
        match text.len() {
            3 | 4 => {
                let a = if text.len() == 4 { nibble(3)? } else { 15 };
                Some(Self::rgba(nibble(0)? * 17, nibble(1)? * 17, nibble(2)? * 17, a * 17))
            }
            6 | 8 => Some(Self::rgba(byte(0)?, byte(2)?, byte(4)?, if text.len() == 8 { byte(6)? } else { 255 })),
            _ => None,
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        let name = name.to_ascii_lowercase();
        if name == "transparent" {
            return Some(Self::TRANSPARENT);
        }
        NAMES.split_ascii_whitespace().filter_map(|n| n.split_once('=')).find(|(n, _)| *n == name).and_then(|(_, hex)| Self::from_hex(hex))
    }

    /// Reads a color that stands alone, as scripts give them. `currentcolor` is black there.
    pub fn read(text: &str) -> Option<Self> {
        Self::parse(crate::token::trim(&crate::tokenize(text)), Color::rgba(0, 0, 0, 255))
    }

    /// Reads one color. `current` stands for `currentcolor`.
    pub(crate) fn parse(part: &[Token], current: Color) -> Option<Self> {
        match part {
            [Token::Hash(hex)] => Self::from_hex(hex),
            [Token::Ident(name)] if name.eq_ignore_ascii_case("currentcolor") => Some(current),
            [Token::Ident(name)] => Self::named(name).or_else(|| Self::system(name)),
            _ => {
                let (name, args) = function(part)?;
                if name == "light-dark" {
                    return Self::parse(crate::token::split_commas(args).first()?, current);
                }
                let name = name.to_ascii_lowercase();
                if name == "color-mix" {
                    return Self::blend(args, current);
                }
                match components(args).as_slice() {
                    [[Token::Ident(from)], origin, rest @ ..] if from.eq_ignore_ascii_case("from") => {
                        Self::function(&name, &relative(&name, Self::parse(origin, current)?, rest)?)
                    }
                    _ => Self::function(&name, args),
                }
            }
        }
    }

    /// `color-mix(in oklab, red 30%, blue)`. All spaces are taken for one of two.
    fn blend(args: &[Token], current: Color) -> Option<Self> {
        let args = split_commas(args);
        let [space, a, b] = args.as_slice() else { return None };
        let space = components(trim(space));
        let [[Token::Ident(word)], [Token::Ident(space)], ..] = space.as_slice() else { return None };
        if !word.eq_ignore_ascii_case("in") {
            return None;
        }
        let one = |part: &[Token]| {
            let (mut color, mut percent) = (None, None);
            for part in components(trim(part)) {
                match part {
                    [Token::Percent(p)] if percent.is_none() => percent = Some(p / 100.0),
                    _ if color.is_none() => color = Some(Self::parse(part, current)?),
                    _ => return None,
                }
            }
            Some((color?, percent))
        };
        let ((a, p), (b, q)) = (one(a)?, one(b)?);
        let (p, q) = match (p, q) {
            (None, None) => (0.5, 0.5),
            (Some(p), None) => (p, 1.0 - p),
            (None, Some(q)) => (1.0 - q, q),
            (Some(p), Some(q)) => (p, q),
        };
        let sum = p + q;
        if sum <= 0.0 || p < 0.0 || q < 0.0 {
            return None;
        }
        let (x, y) = (a.a as f32 / 255.0 * p / sum, b.a as f32 / 255.0 * q / sum);
        let alpha = x + y;
        let part = |a: [f32; 3], b: [f32; 3]| -> [f32; 3] { std::array::from_fn(|i| if alpha > 0.0 { (a[i] * x + b[i] * y) / alpha } else { 0.0 }) };
        let alpha_shown = alpha * sum.min(1.0);
        Some(if space.eq_ignore_ascii_case("srgb") {
            let [r, g, b] = part(a.unit(), b.unit());
            Self::from_unit(r, g, b, alpha_shown)
        } else {
            let [l, m, n] = part(a.to_oklab(), b.to_oklab());
            oklab(l, m, n, alpha_shown)
        })
    }

    fn unit(self) -> [f32; 3] {
        [self.r, self.g, self.b].map(|v| v as f32 / 255.0)
    }

    fn linear(self) -> [f32; 3] {
        self.unit().map(linear)
    }

    fn to_oklab(self) -> [f32; 3] {
        let [r, g, b] = self.linear();
        let x = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let y = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let z = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        [
            0.210_454_26 * x + 0.793_617_8 * y - 0.004_072_047 * z,
            1.977_998_5 * x - 2.428_592_2 * y + 0.450_593_7 * z,
            0.025_904_037 * x + 0.782_771_77 * y - 0.808_675_77 * z,
        ]
    }

    fn to_lab(self) -> [f32; 3] {
        let [r, g, b] = self.linear();
        let f = |v: f32| if v > 0.008_856_452 { v.cbrt() } else { (903.2963 * v + 16.0) / 116.0 };
        let x = f((0.436_074_7 * r + 0.385_064_9 * g + 0.143_080_4 * b) / WHITE[0]);
        let y = f(0.222_504_5 * r + 0.716_878_6 * g + 0.060_616_9 * b);
        let z = f((0.013_932_2 * r + 0.097_104_5 * g + 0.714_173_3 * b) / WHITE[2]);
        [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
    }

    fn to_hsl(self) -> [f32; 3] {
        let [r, g, b] = self.unit();
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let (l, d) = ((max + min) / 2.0, max - min);
        if d == 0.0 {
            return [0.0, 0.0, l * 100.0];
        }
        let hue = if max == r { ((g - b) / d).rem_euclid(6.0) } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
        [hue * 60.0, d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-6) * 100.0, l * 100.0]
    }

    fn system(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "canvas" | "field" => Self::WHITE,
            "canvastext" | "fieldtext" | "buttontext" => Self::BLACK,
            "buttonface" => Self::rgb(239, 239, 239),
            "buttonborder" | "graytext" => Self::rgb(118, 118, 118),
            "linktext" => Self::rgb(0, 0, 238),
            "highlight" => Self::rgb(0, 120, 215),
            "highlighttext" => Self::WHITE,
            _ => return None,
        })
    }

    fn function(name: &str, args: &[Token]) -> Option<Self> {
        if name == "color" {
            let space = args.iter().position(|t| matches!(t, Token::Ident(_)))?;
            let Token::Ident(which) = &args[space] else { return None };
            let c = Self::function("rgb", &args[space + 1..].iter().map(|t| if let Token::Number(n) = t { Token::Percent(n * 100.0) } else { t.clone() }).collect::<Vec<_>>())?;
            return match which.to_ascii_lowercase().as_str() {
                "srgb" => Some(c),
                "display-p3" => {
                    let [r, g, b] = c.linear();
                    let (r, g, b) = (1.224_94 * r - 0.224_94 * g, -0.042_057 * r + 1.042_057 * g, -0.019_638 * r - 0.078_636 * g + 1.098_274 * b);
                    Some(Self::from_unit(gamma(r), gamma(g), gamma(b), c.a as f32 / 255.0))
                }
                _ => None,
            };
        }
        // rgb(1, 2, 3, .5) and rgb(1 2 3 / 50%) read the same once the separators are gone.
        let mut parts = Vec::new();
        for token in args {
            match token {
                Token::Space | Token::Comma | Token::Delim('/') => {}
                Token::Number(n) => parts.push((*n, "")),
                Token::Percent(n) => parts.push((*n, "%")),
                Token::Dimension(n, unit) => parts.push((*n, unit.as_str())),
                Token::Ident(i) if i.eq_ignore_ascii_case("none") => parts.push((0.0, "")),
                _ => return None,
            }
        }
        if !(3..=4).contains(&parts.len()) {
            return None;
        }
        // A number counts as given, a percentage as that part of `whole`.
        let of = |i: usize, whole: f32| if parts[i].1 == "%" { parts[i].0 / 100.0 * whole } else { parts[i].0 };
        let alpha = if parts.len() == 4 { of(3, 1.0) } else { 1.0 };
        let hue = |i: usize| match parts[i].1 {
            "turn" => parts[i].0 * 360.0,
            "rad" => parts[i].0.to_degrees(),
            "grad" => parts[i].0 * 0.9,
            _ => parts[i].0,
        };
        // Saturation and lightness may leave out their "%".
        let percent = |i: usize| (parts[i].0 / 100.0).clamp(0.0, 1.0);
        match name {
            "rgb" | "rgba" => Some(Self::from_unit(of(0, 255.0) / 255.0, of(1, 255.0) / 255.0, of(2, 255.0) / 255.0, alpha)),
            "hsl" | "hsla" => {
                let (r, g, b) = hsl(hue(0), percent(1), percent(2));
                Some(Self::from_unit(r, g, b, alpha))
            }
            "hwb" => {
                let (white, black) = (percent(1), percent(2));
                if white + black >= 1.0 {
                    let gray = white / (white + black);
                    return Some(Self::from_unit(gray, gray, gray, alpha));
                }
                let (r, g, b) = hsl(hue(0), 1.0, 0.5);
                let mix = |v: f32| v * (1.0 - white - black) + white;
                Some(Self::from_unit(mix(r), mix(g), mix(b), alpha))
            }
            "lab" => Some(lab(of(0, 100.0), of(1, 125.0), of(2, 125.0), alpha)),
            "lch" => {
                let (chroma, angle) = (of(1, 150.0), hue(2).to_radians());
                Some(lab(of(0, 100.0), chroma * angle.cos(), chroma * angle.sin(), alpha))
            }
            "oklab" => Some(oklab(of(0, 1.0), of(1, 0.4), of(2, 0.4), alpha)),
            "oklch" => {
                let (chroma, angle) = (of(1, 0.4), hue(2).to_radians());
                Some(oklab(of(0, 1.0), chroma * angle.cos(), chroma * angle.sin(), alpha))
            }
            _ => None,
        }
    }
}

fn hsl(hue: f32, saturation: f32, lightness: f32) -> (f32, f32, f32) {
    let channel = |n: f32| {
        let k = (n + hue.rem_euclid(360.0) / 30.0) % 12.0;
        lightness - saturation * lightness.min(1.0 - lightness) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    (channel(0.0), channel(8.0), channel(4.0))
}

/// The white of `lab()`.
const WHITE: [f32; 3] = [0.964_22, 1.0, 0.825_21];

fn gamma(v: f32) -> f32 {
    if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

fn linear(v: f32) -> f32 {
    if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn lab(l: f32, a: f32, b: f32, alpha: f32) -> Color {
    let y = (l + 16.0) / 116.0;
    let back = |v: f32| if v > 0.206_896_55 { v.powi(3) } else { (116.0 * v - 16.0) / 903.2963 };
    let (x, y, z) = (back(y + a / 500.0) * WHITE[0], back(y), back(y - b / 200.0) * WHITE[2]);
    Color::from_unit(
        gamma(3.134_135_9 * x - 1.617_386_3 * y - 0.490_661_9 * z),
        gamma(-0.978_795_5 * x + 1.916_254_3 * y + 0.033_442_7 * z),
        gamma(0.071_955_4 * x - 0.228_976_8 * y + 1.405_386 * z),
        alpha,
    )
}

/// `r g b / alpha` of another color, where the letters stand for what it is made of.
fn relative(space: &str, origin: Color, parts: &[&[Token]]) -> Option<Vec<Token>> {
    let round = |[l, a, b]: [f32; 3]| [l, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0)];
    let (letters, values) = match space {
        "rgb" | "rgba" => ("rgb", origin.unit().map(|v| v * 255.0)),
        "hsl" | "hsla" => ("hsl", origin.to_hsl()),
        "lab" => ("lab", origin.to_lab()),
        "oklab" => ("lab", origin.to_oklab()),
        "lch" => ("lch", round(origin.to_lab())),
        "oklch" => ("lch", round(origin.to_oklab())),
        _ => return None,
    };
    let value = |name: &str| if name == "alpha" { Some(origin.a as f32 / 255.0) } else { letters.split("").skip(1).position(|l| l == name).filter(|i| *i < 3).map(|i| values[i]) };
    let mut out = Vec::new();
    for part in parts {
        out.push(match part {
            [Token::Ident(name)] if !name.eq_ignore_ascii_case("none") => Token::Number(value(&name.to_ascii_lowercase())?),
            [Token::Function(name), ..] if name == "calc" => {
                let mut left = function(part)?.1;
                let n = sum(&mut left, &value, 0)?;
                trim(left).is_empty().then_some(Token::Number(n))?
            }
            [one] => one.clone(),
            _ => return None,
        });
        out.push(Token::Space);
    }
    if parts.len() == 3 && origin.a < 255 {
        out.push(Token::Number(origin.a as f32 / 255.0));
    }
    Some(out)
}

/// Works out `l * 0.8 + 10`.
fn sum(at: &mut &[Token], value: &dyn Fn(&str) -> Option<f32>, depth: usize) -> Option<f32> {
    fn next<'a>(at: &mut &'a [Token]) -> Option<&'a Token> {
        while let [Token::Space, rest @ ..] = at {
            *at = rest;
        }
        at.first()
    }
    fn one(at: &mut &[Token], value: &dyn Fn(&str) -> Option<f32>, depth: usize) -> Option<f32> {
        let token = next(at)?;
        *at = &at[1..];
        match token {
            Token::Number(n) => Some(*n),
            Token::Percent(p) => Some(p / 100.0),
            Token::Ident(name) => value(&name.to_ascii_lowercase()),
            Token::Open('(') if depth < 16 => {
                let inside = sum(at, value, depth + 1)?;
                matches!(next(at)?, Token::Close(_)).then(|| *at = &at[1..])?;
                Some(inside)
            }
            _ => None,
        }
    }
    let mut all = 0.0;
    let mut sign = 1.0;
    loop {
        let mut product = one(at, value, depth)?;
        while let Some(Token::Delim(c @ ('*' | '/'))) = next(at) {
            *at = &at[1..];
            let by = one(at, value, depth)?;
            product = if *c == '*' { product * by } else { product / by };
        }
        all += sign * product;
        match next(at) {
            Some(Token::Delim(c @ ('+' | '-'))) => {
                *at = &at[1..];
                sign = if *c == '+' { 1.0 } else { -1.0 };
            }
            _ => return Some(all),
        }
    }
}

fn oklab(l: f32, a: f32, b: f32, alpha: f32) -> Color {
    let x = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let y = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let z = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    Color::from_unit(
        gamma(4.076_741_7 * x - 3.307_711_6 * y + 0.230_969_94 * z),
        gamma(-1.268_438 * x + 2.609_757_4 * y - 0.341_319_4 * z),
        gamma(-0.004_196_086_3 * x - 0.703_418_6 * y + 1.707_614_7 * z),
        alpha,
    )
}

const NAMES: &str = "aliceblue=f0f8ff antiquewhite=faebd7 aqua=00ffff aquamarine=7fffd4 azure=f0ffff beige=f5f5dc bisque=ffe4c4 black=000000 blanchedalmond=ffebcd blue=0000ff blueviolet=8a2be2 brown=a52a2a burlywood=deb887 cadetblue=5f9ea0 chartreuse=7fff00 chocolate=d2691e coral=ff7f50 cornflowerblue=6495ed cornsilk=fff8dc crimson=dc143c cyan=00ffff darkblue=00008b darkcyan=008b8b darkgoldenrod=b8860b darkgray=a9a9a9 darkgreen=006400 darkgrey=a9a9a9 darkkhaki=bdb76b darkmagenta=8b008b darkolivegreen=556b2f darkorange=ff8c00 darkorchid=9932cc darkred=8b0000 darksalmon=e9967a darkseagreen=8fbc8f darkslateblue=483d8b darkslategray=2f4f4f darkslategrey=2f4f4f darkturquoise=00ced1 darkviolet=9400d3 deeppink=ff1493 deepskyblue=00bfff dimgray=696969 dimgrey=696969 dodgerblue=1e90ff firebrick=b22222 floralwhite=fffaf0 forestgreen=228b22 fuchsia=ff00ff gainsboro=dcdcdc ghostwhite=f8f8ff gold=ffd700 goldenrod=daa520 gray=808080 green=008000 greenyellow=adff2f grey=808080 honeydew=f0fff0 hotpink=ff69b4 indianred=cd5c5c indigo=4b0082 ivory=fffff0 khaki=f0e68c lavender=e6e6fa lavenderblush=fff0f5 lawngreen=7cfc00 lemonchiffon=fffacd lightblue=add8e6 lightcoral=f08080 lightcyan=e0ffff lightgoldenrodyellow=fafad2 lightgray=d3d3d3 lightgreen=90ee90 lightgrey=d3d3d3 lightpink=ffb6c1 lightsalmon=ffa07a lightseagreen=20b2aa lightskyblue=87cefa lightslategray=778899 lightslategrey=778899 lightsteelblue=b0c4de lightyellow=ffffe0 lime=00ff00 limegreen=32cd32 linen=faf0e6 magenta=ff00ff maroon=800000 mediumaquamarine=66cdaa mediumblue=0000cd mediumorchid=ba55d3 mediumpurple=9370db mediumseagreen=3cb371 mediumslateblue=7b68ee mediumspringgreen=00fa9a mediumturquoise=48d1cc mediumvioletred=c71585 midnightblue=191970 mintcream=f5fffa mistyrose=ffe4e1 moccasin=ffe4b5 navajowhite=ffdead navy=000080 oldlace=fdf5e6 olive=808000 olivedrab=6b8e23 orange=ffa500 orangered=ff4500 orchid=da70d6 palegoldenrod=eee8aa palegreen=98fb98 paleturquoise=afeeee palevioletred=db7093 papayawhip=ffefd5 peachpuff=ffdab9 peru=cd853f pink=ffc0cb plum=dda0dd powderblue=b0e0e6 purple=800080 rebeccapurple=663399 red=ff0000 rosybrown=bc8f8f royalblue=4169e1 saddlebrown=8b4513 salmon=fa8072 sandybrown=f4a460 seagreen=2e8b57 seashell=fff5ee sienna=a0522d silver=c0c0c0 skyblue=87ceeb slateblue=6a5acd slategray=708090 slategrey=708090 snow=fffafa springgreen=00ff7f steelblue=4682b4 tan=d2b48c teal=008080 thistle=d8bfd8 tomato=ff6347 turquoise=40e0d0 violet=ee82ee wheat=f5deb3 white=ffffff whitesmoke=f5f5f5 yellow=ffff00 yellowgreen=9acd32";
