//! Transforms and bounds.

/// Maps (x, y) to (a x + c y + e, b x + d y + f).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Transform {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

impl Transform {
    pub const NONE: Transform = Transform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };

    pub fn new([a, b, c, d, e, f]: [f32; 6]) -> Self {
        Self { a, b, c, d, e, f }
    }

    pub fn translate(x: f32, y: f32) -> Self {
        Self { e: x, f: y, ..Self::NONE }
    }

    pub fn scale(x: f32, y: f32) -> Self {
        Self { a: x, d: y, ..Self::NONE }
    }

    /// Clockwise.
    pub fn rotate(degrees: f32) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Self { a: cos, b: sin, c: -sin, d: cos, e: 0.0, f: 0.0 }
    }

    pub fn skew(x: f32, y: f32) -> Self {
        Self { b: y.to_radians().tan(), c: x.to_radians().tan(), ..Self::NONE }
    }

    /// This one first, and then the other.
    pub fn then(&self, o: &Transform) -> Self {
        Self {
            a: self.a * o.a + self.b * o.c,
            b: self.a * o.b + self.b * o.d,
            c: self.c * o.a + self.d * o.c,
            d: self.c * o.b + self.d * o.d,
            e: self.e * o.a + self.f * o.c + o.e,
            f: self.e * o.b + self.f * o.d + o.f,
        }
    }

    pub fn apply(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }

    /// What undoes this. None if everything ends up on one line.
    pub fn inverse(&self) -> Option<Self> {
        let size = self.a * self.d - self.b * self.c;
        if size.abs() < 1e-9 || !size.is_finite() {
            return None;
        }
        let (a, b, c, d) = (self.d / size, -self.b / size, -self.c / size, self.a / size);
        Some(Self { a, b, c, d, e: -(self.e * a + self.f * c), f: -(self.e * b + self.f * d) })
    }

    /// How much larger things become, on average.
    pub fn factor(&self) -> f32 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }
}

/// The smallest rectangle around something.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bounds {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Bounds {
    pub fn at((x, y): (f32, f32)) -> Self {
        Self { left: x, top: y, right: x, bottom: y }
    }

    pub fn add(&mut self, (x, y): (f32, f32)) {
        self.left = self.left.min(x);
        self.right = self.right.max(x);
        self.top = self.top.min(y);
        self.bottom = self.bottom.max(y);
    }

    pub fn join(a: Option<Bounds>, b: Option<Bounds>) -> Option<Bounds> {
        match (a, b) {
            (Some(mut a), Some(b)) => {
                a.add((b.left, b.top));
                a.add((b.right, b.bottom));
                Some(a)
            }
            (a, b) => a.or(b),
        }
    }

    pub fn moved(&self, by: &Transform) -> Bounds {
        let mut out = Bounds::at(by.apply((self.left, self.top)));
        for corner in [(self.right, self.top), (self.right, self.bottom), (self.left, self.bottom)] {
            out.add(by.apply(corner));
        }
        out
    }

    pub fn width(&self) -> f32 {
        self.right - self.left
    }

    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }

    /// What brings the square from 0 to 1 onto this. There is none for lines.
    pub fn unit(&self) -> Option<Transform> {
        (self.width() > 0.0 && self.height() > 0.0)
            .then(|| Transform::scale(self.width(), self.height()).then(&Transform::translate(self.left, self.top)))
    }
}
