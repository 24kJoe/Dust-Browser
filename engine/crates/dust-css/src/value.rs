//! Lengths, percentages and `calc()`.

use std::rc::Rc;

use crate::token::{Token, closing, function, split_commas, trim};

/// A size whose font- and window-relative units are resolved; only percentages are left.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Length {
    #[default]
    Auto,
    Px(f32),
    /// 100.0 is the whole.
    Percent(f32),
    Calc(Rc<Calc>),
    MinContent,
    MaxContent,
    FitContent,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Calc {
    Sum { px: f32, percent: f32 },
    Add(Box<Calc>, Box<Calc>),
    Scale(Box<Calc>, f32),
    Min(Vec<Calc>),
    Max(Vec<Calc>),
    /// To multiples of the second one.
    Round(Rounding, Box<Calc>, Box<Calc>),
    Abs(Box<Calc>),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rounding {
    Nearest,
    Up,
    Down,
    ToZero,
    /// What is left over: with the sign of the second value, or of the first.
    Mod,
    Rem,
}

impl Rounding {
    fn of(self, value: f32, step: f32) -> f32 {
        if step == 0.0 {
            return value;
        }
        let (size, parts) = (step.abs(), value / step.abs());
        match self {
            // Halves go up, also below zero.
            Rounding::Nearest => (parts + 0.5).floor() * size,
            Rounding::Up => parts.ceil() * size,
            Rounding::Down => parts.floor() * size,
            Rounding::ToZero => parts.trunc() * size,
            Rounding::Mod => value - (value / step).floor() * step,
            Rounding::Rem => value % step,
        }
    }
}

impl Calc {
    fn resolve(&self, base: f32) -> f32 {
        match self {
            Calc::Sum { px, percent } => px + base * percent / 100.0,
            Calc::Add(a, b) => a.resolve(base) + b.resolve(base),
            Calc::Scale(a, by) => a.resolve(base) * by,
            Calc::Min(all) => all.iter().map(|c| c.resolve(base)).fold(f32::INFINITY, f32::min),
            Calc::Max(all) => all.iter().map(|c| c.resolve(base)).fold(f32::NEG_INFINITY, f32::max),
            Calc::Round(how, value, step) => how.of(value.resolve(base), step.resolve(base)),
            Calc::Abs(a) => a.resolve(base).abs(),
        }
    }

    /// Simply a size, if it does not depend on anything any more.
    fn settled(self) -> Calc {
        if self.has_percent() { self } else { Calc::Sum { px: self.resolve(0.0), percent: 0.0 } }
    }

    fn has_percent(&self) -> bool {
        match self {
            Calc::Sum { percent, .. } => *percent != 0.0,
            Calc::Add(a, b) | Calc::Round(_, a, b) => a.has_percent() || b.has_percent(),
            Calc::Scale(a, _) | Calc::Abs(a) => a.has_percent(),
            Calc::Min(all) | Calc::Max(all) => all.iter().any(Calc::has_percent),
        }
    }
}

impl Length {
    pub const ZERO: Length = Length::Px(0.0);

    /// In pixels, with percentages of `base`. Nothing for `auto` and the content sizes.
    pub fn resolve(&self, base: f32) -> Option<f32> {
        match self {
            Length::Px(px) => Some(*px),
            Length::Percent(p) => Some(base * p / 100.0),
            Length::Calc(calc) => Some(calc.resolve(base)),
            _ => None,
        }
    }

    /// Like `resolve`, but a percentage of an unknown size gives nothing.
    pub fn resolve_in(&self, base: Option<f32>) -> Option<f32> {
        match base {
            Some(base) => self.resolve(base),
            None if self.has_percent() => None,
            None => self.resolve(0.0),
        }
    }

    pub fn or_zero(&self, base: f32) -> f32 {
        self.resolve(base).unwrap_or(0.0)
    }

    pub fn has_percent(&self) -> bool {
        match self {
            Length::Percent(_) => true,
            Length::Calc(calc) => calc.has_percent(),
            _ => false,
        }
    }

    pub fn is_auto(&self) -> bool {
        *self == Length::Auto
    }
}

/// What relative units are relative to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Units {
    pub em: f32,
    pub rem: f32,
    pub width: f32,
    pub height: f32,
}

impl Units {
    fn px(&self, value: f32, unit: &str) -> Option<f32> {
        // The small, large and dynamic window sizes are all the same here.
        let window = unit.strip_prefix(['s', 'l', 'd']).filter(|u| u.starts_with('v')).unwrap_or(unit);
        Some(
            value
                * match window {
                    "px" => 1.0,
                    "em" => self.em,
                    "rem" => self.rem,
                    "ex" | "ch" => self.em * 0.5,
                    "vw" | "vi" => self.width / 100.0,
                    "vh" | "vb" => self.height / 100.0,
                    "vmin" => self.width.min(self.height) / 100.0,
                    "vmax" => self.width.max(self.height) / 100.0,
                    "in" => 96.0,
                    "pt" => 96.0 / 72.0,
                    "pc" => 16.0,
                    "cm" => 96.0 / 2.54,
                    "mm" => 96.0 / 25.4,
                    "q" => 96.0 / 101.6,
                    _ => return None,
                },
        )
    }

    /// One length or percentage; `auto` and the like are up to the property.
    pub fn length(&self, part: &[Token]) -> Option<Length> {
        match part {
            [Token::Number(0.0)] => Some(Length::ZERO),
            [Token::Dimension(value, unit)] => self.px(*value, unit).map(Length::Px),
            [Token::Percent(p)] => Some(Length::Percent(*p)),
            _ => {
                function(part)?;
                match self.operand(part, 0)? {
                    Value::Size(Calc::Sum { px, percent: 0.0 }) => Some(Length::Px(px)),
                    Value::Size(Calc::Sum { px: 0.0, percent }) => Some(Length::Percent(percent)),
                    Value::Size(calc) if !calc.has_percent() => Some(Length::Px(calc.resolve(0.0))),
                    Value::Size(calc) => Some(Length::Calc(Rc::new(calc))),
                    Value::Number(_) => None,
                }
            }
        }
    }

    /// A length without percentages, in pixels.
    pub fn absolute(&self, part: &[Token]) -> Option<f32> {
        match self.length(part)? {
            Length::Px(px) => Some(px),
            _ => None,
        }
    }

    pub fn number(&self, part: &[Token]) -> Option<f32> {
        match part {
            [Token::Number(n)] => Some(*n),
            _ => {
                function(part)?;
                match self.operand(part, 0)? {
                    Value::Number(n) => Some(n),
                    Value::Size(_) => None,
                }
            }
        }
    }

    /// A number, a size, a function or something in brackets.
    fn operand(&self, part: &[Token], depth: usize) -> Option<Value> {
        if depth > 24 {
            return None;
        }
        let size = |px, percent| Some(Value::Size(Calc::Sum { px, percent }));
        match part {
            [Token::Number(n)] => return Some(Value::Number(*n)),
            [Token::Percent(p)] => return size(0.0, *p),
            [Token::Dimension(value, unit)] => return size(self.px(*value, unit)?, 0.0),
            [Token::Ident(name)] if name.eq_ignore_ascii_case("pi") => return Some(Value::Number(std::f32::consts::PI)),
            [Token::Open('('), inner @ .., Token::Close(')')] => return self.sum(inner, depth + 1),
            _ => {}
        }
        let (name, args) = function(part)?;
        let args = split_commas(args);
        let round = |how: Rounding, value: &[Token], step: Option<&&[Token]>| {
            Some(match (self.sum(value, depth + 1)?, step) {
                (Value::Number(a), None) => Value::Number(how.of(a, 1.0)),
                (a, Some(b)) => match (a, self.sum(b, depth + 1)?) {
                    (Value::Number(a), Value::Number(b)) => Value::Number(how.of(a, b)),
                    (Value::Size(a), Value::Size(b)) => Value::Size(Calc::Round(how, Box::new(a), Box::new(b)).settled()),
                    _ => return None,
                },
                _ => return None,
            })
        };
        let number = |at: usize| if let Value::Number(n) = self.sum(args.get(at)?, depth + 1)? { Some(n) } else { None };
        // Angles come as degrees or as plain radians.
        let angle = || match trim(args.first()?) {
            [Token::Dimension(..)] => crate::svg::degrees(trim(args[0])).map(f32::to_radians),
            _ => number(0),
        };
        let each = || args.iter().map(|a| self.sum(a, depth + 1)).collect::<Option<Vec<_>>>();
        match (name, args.len()) {
            ("calc" | "-webkit-calc", 1) => return self.sum(args[0], depth + 1),
            ("min", _) => Value::extreme(each()?, Calc::Min, f32::min),
            ("max", _) => Value::extreme(each()?, Calc::Max, f32::max),
            ("clamp", 3) => {
                let mut all = each()?.into_iter();
                let (low, value, high) = (all.next()?, all.next()?, all.next()?);
                let upper = Value::extreme(vec![value, high], Calc::Min, f32::min)?;
                Value::extreme(vec![low, upper], Calc::Max, f32::max)
            }
            ("round", 1 | 2 | 3) => {
                let how = match crate::properties::keyword(trim(args[0])).as_deref() {
                    Some("nearest") => Some(Rounding::Nearest),
                    Some("up") => Some(Rounding::Up),
                    Some("down") => Some(Rounding::Down),
                    Some("to-zero") => Some(Rounding::ToZero),
                    _ => None,
                };
                let rest = &args[how.is_some() as usize..];
                if rest.len() > 2 {
                    return None;
                }
                round(how.unwrap_or(Rounding::Nearest), rest.first()?, rest.get(1))
            }
            ("mod", 2) => round(Rounding::Mod, args[0], args.get(1)),
            ("rem", 2) => round(Rounding::Rem, args[0], args.get(1)),
            ("abs", 1) => Some(match self.sum(args[0], depth + 1)? {
                Value::Number(n) => Value::Number(n.abs()),
                Value::Size(calc) => Value::Size(Calc::Abs(Box::new(calc)).settled()),
            }),
            ("sign", 1) => Some(Value::Number(match self.sum(args[0], depth + 1)? {
                Value::Number(n) if n == 0.0 => 0.0,
                Value::Number(n) => n.signum(),
                Value::Size(calc) if !calc.has_percent() => Some(calc.resolve(0.0)).filter(|n| *n != 0.0).map_or(0.0, f32::signum),
                Value::Size(_) => return None,
            })),
            ("sqrt", 1) => number(0).map(|n| Value::Number(n.sqrt())),
            ("exp", 1) => number(0).map(|n| Value::Number(n.exp())),
            ("pow", 2) => Some(Value::Number(number(0)?.powf(number(1)?))),
            ("log", 1) => number(0).map(|n| Value::Number(n.ln())),
            ("log", 2) => Some(Value::Number(number(0)?.log(number(1)?))),
            ("sin", 1) => angle().map(|a| Value::Number(a.sin())),
            ("cos", 1) => angle().map(|a| Value::Number(a.cos())),
            ("tan", 1) => angle().map(|a| Value::Number(a.tan())),
            _ => None,
        }
        // Nothing that is no number at all gets any further.
        .filter(|v| !matches!(v, Value::Number(n) if !n.is_finite()))
    }

    fn sum(&self, tokens: &[Token], depth: usize) -> Option<Value> {
        let mut total: Option<Value> = None;
        let mut minus = false;
        let mut start = 0;
        let mut at = 0;
        let tokens = trim(tokens);
        loop {
            // A plus or minus only counts with space around it; "1px -1px" has none.
            let operator = match tokens.get(at) {
                None => None,
                Some(Token::Delim(c @ ('+' | '-'))) if at > start && tokens[at - 1] == Token::Space => Some(*c),
                Some(Token::Open(_) | Token::Function(_)) => {
                    at = (closing(tokens, at) + 1).min(tokens.len());
                    continue;
                }
                Some(_) => {
                    at += 1;
                    continue;
                }
            };
            let term = self.product(&tokens[start..at], depth)?;
            let term = if minus { term.scale(-1.0) } else { term };
            total = Some(match total {
                None => term,
                Some(sum) => sum.add(term)?,
            });
            match operator {
                None => return total,
                Some(c) => minus = c == '-',
            }
            at += 1;
            start = at;
        }
    }

    fn product(&self, tokens: &[Token], depth: usize) -> Option<Value> {
        let parts = crate::token::components(tokens);
        let mut value = self.operand(parts.first()?, depth)?;
        for pair in parts[1..].chunks(2) {
            let [operator, operand] = pair else { return None };
            let by = self.operand(operand, depth)?;
            value = match (operator, value, by) {
                ([Token::Delim('*')], value, Value::Number(n)) | ([Token::Delim('*')], Value::Number(n), value) => value.scale(n),
                ([Token::Delim('/')], value, Value::Number(n)) if n != 0.0 => value.scale(1.0 / n),
                _ => return None,
            };
        }
        Some(value)
    }
}

enum Value {
    Number(f32),
    Size(Calc),
}

impl Value {
    fn scale(self, by: f32) -> Value {
        match self {
            Value::Number(n) => Value::Number(n * by),
            Value::Size(Calc::Sum { px, percent }) => Value::Size(Calc::Sum { px: px * by, percent: percent * by }),
            Value::Size(calc) => Value::Size(Calc::Scale(Box::new(calc), by)),
        }
    }

    fn add(self, other: Value) -> Option<Value> {
        Some(match (self, other) {
            (Value::Number(a), Value::Number(b)) => Value::Number(a + b),
            (Value::Size(Calc::Sum { px, percent }), Value::Size(Calc::Sum { px: x, percent: p })) => {
                Value::Size(Calc::Sum { px: px + x, percent: percent + p })
            }
            (Value::Size(a), Value::Size(b)) => Value::Size(Calc::Add(Box::new(a), Box::new(b))),
            _ => return None,
        })
    }

    fn extreme(all: Vec<Value>, make: fn(Vec<Calc>) -> Calc, pick: fn(f32, f32) -> f32) -> Option<Value> {
        let numbers: Vec<f32> = all.iter().filter_map(|v| if let Value::Number(n) = v { Some(*n) } else { None }).collect();
        if numbers.len() == all.len() {
            return numbers.into_iter().reduce(pick).map(Value::Number);
        }
        let sizes: Option<Vec<Calc>> = all.into_iter().map(|v| if let Value::Size(c) = v { Some(c) } else { None }).collect();
        sizes.map(|s| Value::Size(make(s)))
    }
}
