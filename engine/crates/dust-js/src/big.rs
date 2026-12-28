//! Whole numbers of any size (`10n`).

use std::cmp::Ordering;

/// More than a million bits help nobody but those who want to use up time.
const MAX_PARTS: usize = 1 << 15;

/// The sign and the amount in parts of 32 bits, the lowest first and none of them needlessly.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Big {
    negative: bool,
    parts: Vec<u32>,
}

fn compare(a: &[u32], b: &[u32]) -> Ordering {
    a.len().cmp(&b.len()).then_with(|| a.iter().rev().cmp(b.iter().rev()))
}

fn add(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len().max(b.len()) + 1);
    let mut carry = 0u64;
    for i in 0..a.len().max(b.len()) {
        let sum = *a.get(i).unwrap_or(&0) as u64 + *b.get(i).unwrap_or(&0) as u64 + carry;
        out.push(sum as u32);
        carry = sum >> 32;
    }
    out.push(carry as u32);
    out
}

/// `a` must not be smaller.
fn sub(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut borrow = 0i64;
    let each = a.iter().enumerate().map(|(i, &x)| {
        let d = x as i64 - *b.get(i).unwrap_or(&0) as i64 - borrow;
        borrow = (d < 0) as i64;
        d as u32
    });
    each.collect()
}

impl Big {
    fn new(negative: bool, mut parts: Vec<u32>) -> Self {
        while parts.last() == Some(&0) {
            parts.pop();
        }
        Self { negative: negative && !parts.is_empty(), parts }
    }

    fn checked(negative: bool, parts: Vec<u32>) -> Option<Self> {
        let value = Self::new(negative, parts);
        (value.parts.len() <= MAX_PARTS).then_some(value)
    }

    pub fn from_f64(value: f64) -> Option<Self> {
        if !value.is_finite() || value.fract() != 0.0 {
            return None;
        }
        let bits = value.abs().to_bits();
        let exponent = (bits >> 52) as i32 - 1075;
        let whole = Self::from_u64((bits & ((1 << 52) - 1)) | 1 << 52);
        if value == 0.0 {
            return Some(Self::default());
        }
        let mut out = if exponent >= 0 { whole.shift_left(exponent as usize)? } else { whole.shift_right(-exponent as usize) };
        out.negative = value < 0.0;
        Some(out)
    }

    pub fn from_u64(value: u64) -> Self {
        Self::new(false, vec![value as u32, (value >> 32) as u32])
    }

    pub fn from_i64(value: i64) -> Self {
        let mut out = Self::from_u64(value.unsigned_abs());
        out.negative = value < 0;
        out
    }

    /// The lowest 64 bits, as if there were endless sign bits.
    pub fn to_u64(&self) -> u64 {
        let low = *self.parts.first().unwrap_or(&0) as u64 | (*self.parts.get(1).unwrap_or(&0) as u64) << 32;
        if self.negative { low.wrapping_neg() } else { low }
    }

    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (radix, digits) = match text.get(..2) {
            Some("0x" | "0X") => (16, &text[2..]),
            Some("0o" | "0O") => (8, &text[2..]),
            Some("0b" | "0B") => (2, &text[2..]),
            _ => (10, text),
        };
        let (negative, digits) = match digits.strip_prefix('-') {
            Some(rest) if radix == 10 => (true, rest),
            _ => (false, digits),
        };
        if digits.is_empty() && !text.is_empty() || digits.len() > 300_000 {
            return None;
        }
        let mut parts: Vec<u32> = Vec::new();
        for c in digits.chars() {
            let mut carry = c.to_digit(radix)? as u64;
            for p in &mut parts {
                let v = *p as u64 * radix as u64 + carry;
                *p = v as u32;
                carry = v >> 32;
            }
            if carry > 0 {
                parts.push(carry as u32);
            }
        }
        Self::checked(negative, parts)
    }

    pub fn to_text(&self, radix: u32) -> String {
        if self.is_zero() {
            return "0".into();
        }
        // Several digits at once.
        let (mut chunk, mut count) = (radix as u64, 1);
        while chunk * (radix as u64) < 1 << 32 {
            chunk *= radix as u64;
            count += 1;
        }
        let mut parts = self.parts.clone();
        let mut out = Vec::new();
        while !parts.is_empty() {
            let mut rest = 0u64;
            for p in parts.iter_mut().rev() {
                let v = rest << 32 | *p as u64;
                *p = (v / chunk) as u32;
                rest = v % chunk;
            }
            while parts.last() == Some(&0) {
                parts.pop();
            }
            for _ in 0..count {
                out.push(char::from_digit((rest % radix as u64) as u32, radix).unwrap());
                rest /= radix as u64;
            }
        }
        while out.last() == Some(&'0') {
            out.pop();
        }
        if self.negative {
            out.push('-');
        }
        out.into_iter().rev().collect()
    }

    pub fn to_f64(&self) -> f64 {
        // The conversion of text rounds properly.
        if self.parts.len() > 40 {
            return if self.negative { f64::NEG_INFINITY } else { f64::INFINITY };
        }
        self.to_text(10).parse().unwrap_or(f64::NAN)
    }

    pub fn is_zero(&self) -> bool {
        self.parts.is_empty()
    }

    pub fn negate(&self) -> Self {
        Self::new(!self.negative, self.parts.clone())
    }

    pub fn add(&self, other: &Self) -> Option<Self> {
        if self.negative == other.negative {
            return Self::checked(self.negative, add(&self.parts, &other.parts));
        }
        match compare(&self.parts, &other.parts) {
            Ordering::Less => Self::checked(other.negative, sub(&other.parts, &self.parts)),
            _ => Self::checked(self.negative, sub(&self.parts, &other.parts)),
        }
    }

    pub fn sub(&self, other: &Self) -> Option<Self> {
        self.add(&other.negate())
    }

    pub fn mul(&self, other: &Self) -> Option<Self> {
        if self.parts.len() + other.parts.len() > MAX_PARTS {
            return None;
        }
        let mut out = vec![0u32; self.parts.len() + other.parts.len()];
        for (i, &a) in self.parts.iter().enumerate() {
            let mut carry = 0u64;
            for (j, &b) in other.parts.iter().enumerate() {
                let v = a as u64 * b as u64 + out[i + j] as u64 + carry;
                out[i + j] = v as u32;
                carry = v >> 32;
            }
            out[i + other.parts.len()] = carry as u32;
        }
        Some(Self::new(self.negative != other.negative, out))
    }

    /// Quotient and remainder, rounded towards zero. None when dividing by nothing.
    pub fn divide(&self, other: &Self) -> Option<(Self, Self)> {
        if other.is_zero() {
            return None;
        }
        if compare(&self.parts, &other.parts) == Ordering::Less {
            return Some((Self::default(), self.clone()));
        }
        let mut quotient = vec![0u32; self.parts.len()];
        let mut rest: Vec<u32> = Vec::new();
        if let [single] = other.parts[..] {
            let mut r = 0u64;
            for (i, &p) in self.parts.iter().enumerate().rev() {
                let v = r << 32 | p as u64;
                quotient[i] = (v / single as u64) as u32;
                r = v % single as u64;
            }
            rest.push(r as u32);
        } else {
            for bit in (0..self.parts.len() * 32).rev() {
                let mut carry = self.parts[bit / 32] >> (bit % 32) & 1;
                for p in &mut rest {
                    let next = *p >> 31;
                    *p = *p << 1 | carry;
                    carry = next;
                }
                if carry > 0 {
                    rest.push(carry);
                }
                if compare(&rest, &other.parts) != Ordering::Less {
                    rest = sub(&rest, &other.parts);
                    while rest.last() == Some(&0) {
                        rest.pop();
                    }
                    quotient[bit / 32] |= 1 << (bit % 32);
                }
            }
        }
        Some((Self::new(self.negative != other.negative, quotient), Self::new(self.negative, rest)))
    }

    pub fn power(&self, exponent: &Self) -> Option<Self> {
        let mut left = exponent.to_u64();
        if exponent.negative || exponent.parts.len() > 2 {
            return None;
        }
        let mut out = Self::from_u64(1);
        let mut base = self.clone();
        while left > 0 {
            if left & 1 == 1 {
                out = out.mul(&base)?;
            }
            left >>= 1;
            if left > 0 {
                base = base.mul(&base)?;
            }
        }
        Some(out)
    }

    pub fn shift_left(&self, by: usize) -> Option<Self> {
        if by / 32 + self.parts.len() > MAX_PARTS {
            return None;
        }
        let mut out = vec![0u32; by / 32];
        let mut carry = 0u64;
        for &p in &self.parts {
            let v = (p as u64) << (by % 32) | carry;
            out.push(v as u32);
            carry = v >> 32;
        }
        out.push(carry as u32);
        Some(Self::new(self.negative, out))
    }

    /// Rounds down, also for negative numbers.
    pub fn shift_right(&self, by: usize) -> Self {
        let skip = by / 32;
        let mut out = Vec::new();
        for i in skip..self.parts.len() {
            let high = *self.parts.get(i + 1).unwrap_or(&0) as u64;
            out.push(((high << 32 | self.parts[i] as u64) >> (by % 32)) as u32);
        }
        let lost = self.parts.iter().take(skip).any(|&p| p != 0) || self.parts.get(skip).is_some_and(|&p| p & ((1u64 << (by % 32)) - 1) as u32 != 0);
        let out = Self::new(self.negative, out);
        if self.negative && lost {
            if out.is_zero() { Self::from_i64(-1) } else { out.sub(&Self::from_u64(1)).unwrap_or_default() }
        } else {
            out
        }
    }

    pub fn shift(&self, by: &Self, left: bool) -> Option<Self> {
        let amount = if by.parts.len() > 1 { usize::MAX / 2 } else { *by.parts.first().unwrap_or(&0) as usize };
        if self.is_zero() || amount == 0 {
            return Some(self.clone());
        }
        if left != by.negative { self.shift_left(amount) } else { Some(self.shift_right(amount)) }
    }

    /// As bits with endless sign bits, `count` parts of them.
    fn bits(&self, count: usize) -> Vec<u32> {
        let mut out: Vec<u32> = (0..count).map(|i| *self.parts.get(i).unwrap_or(&0)).collect();
        if self.negative {
            let mut carry = true;
            for p in &mut out {
                let (v, over) = (!*p).overflowing_add(carry as u32);
                *p = v;
                carry = over;
            }
        }
        out
    }

    fn from_bits(bits: Vec<u32>) -> Self {
        let negative = bits.last().is_some_and(|&p| p >> 31 == 1);
        if !negative {
            return Self::new(false, bits);
        }
        let out = Self { negative: true, parts: bits };
        let len = out.parts.len();
        Self::new(true, out.bits(len))
    }

    pub fn bitwise(&self, other: &Self, op: fn(u32, u32) -> u32) -> Self {
        let count = self.parts.len().max(other.parts.len()) + 1;
        Self::from_bits(self.bits(count).into_iter().zip(other.bits(count)).map(|(a, b)| op(a, b)).collect())
    }

    /// What is left in so many bits, with or without a sign.
    pub fn wrap(&self, bits: usize, signed: bool) -> Self {
        if bits == 0 {
            return Self::default();
        }
        let count = bits.div_ceil(32).min(MAX_PARTS);
        let mut parts = self.bits(count);
        if bits % 32 != 0 && count == bits.div_ceil(32) {
            let top = parts.last_mut().unwrap();
            let used = bits % 32;
            let sign = signed && *top >> (used - 1) & 1 == 1;
            *top &= (1 << used) - 1;
            if sign {
                *top |= !((1 << used) - 1);
            }
        }
        if signed { Self::from_bits(parts) } else { Self::new(false, parts) }
    }

    pub fn compare_f64(&self, value: f64) -> Option<Ordering> {
        if value.is_nan() {
            return None;
        }
        if value.is_infinite() {
            return Some(if value > 0.0 { Ordering::Less } else { Ordering::Greater });
        }
        let whole = Self::from_f64(value.floor())?;
        Some(match self.cmp(&whole) {
            Ordering::Equal if value.fract() != 0.0 => Ordering::Less,
            other => other,
        })
    }
}

impl PartialOrd for Big {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Big {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.negative, other.negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => compare(&self.parts, &other.parts),
            (true, true) => compare(&other.parts, &self.parts),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn big(text: &str) -> Big {
        Big::parse(text).unwrap()
    }

    #[test]
    fn arithmetic() {
        let a = big("123456789012345678901234567890");
        let b = big("-987654321098765432109876543210");
        assert_eq!(a.add(&b).unwrap().to_text(10), "-864197532086419753208641975320");
        assert_eq!(a.mul(&b).unwrap().to_text(10), "-121932631137021795226185032733622923332237463801111263526900");
        let (q, r) = b.divide(&a).unwrap();
        assert_eq!((q.to_text(10), r.to_text(10)), ("-8".into(), "-9000000000900000000090".into()));
        assert_eq!(big("2").power(&big("100")).unwrap().to_text(16), "10000000000000000000000000");
        assert!(a.divide(&Big::default()).is_none() && big("2").power(&big("99999999999")).is_none());
    }

    #[test]
    fn bits() {
        assert_eq!((big("-5").shift_right(1).to_text(10), big("-1").shift_right(100).to_text(10), big("5").shift_left(70).unwrap().shift_right(70).to_text(10)), ("-3".into(), "-1".into(), "5".into()));
        assert_eq!((big("-6").bitwise(&big("3"), |a, b| a & b).to_text(10), big("-6").bitwise(&big("3"), |a, b| a | b).to_text(10)), ("2".into(), "-5".into()));
        assert_eq!((big("257").wrap(8, false).to_text(10), big("255").wrap(8, true).to_text(10), big("-1").wrap(64, false).to_text(10)), ("1".into(), "-1".into(), "18446744073709551615".into()));
        assert_eq!((Big::from_f64(-1e20).unwrap().to_text(10), big("9007199254740993").to_f64()), ("-100000000000000000000".into(), 9007199254740992.0));
        assert_eq!(big("5").compare_f64(5.5), Some(Ordering::Less));
    }
}
