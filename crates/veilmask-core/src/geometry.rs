use serde::{Deserialize, Serialize};

/// Axis-aligned rectangle in pixel coordinates (x, y = top-left).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: u32, h: u32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn from_corners(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        let (x0, x1) = (x0.min(x1), x0.max(x1));
        let (y0, y1) = (y0.min(y1), y0.max(y1));
        let x = x0.floor() as i32;
        let y = y0.floor() as i32;
        let r = x1.ceil() as i32;
        let b = y1.ceil() as i32;
        Rect::new(x, y, (r - x).max(0) as u32, (b - y).max(0) as u32)
    }

    pub fn right(&self) -> i32 {
        self.x + self.w as i32
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h as i32
    }

    pub fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    pub fn area(&self) -> u64 {
        self.w as u64 * self.h as u64
    }

    /// Grow by `px` on every side.
    pub fn pad(&self, px: i32) -> Rect {
        let w = (self.w as i32 + 2 * px).max(0) as u32;
        let h = (self.h as i32 + 2 * px).max(0) as u32;
        Rect::new(self.x - px, self.y - px, w, h)
    }

    pub fn translate(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    pub fn union(&self, o: &Rect) -> Rect {
        if self.is_empty() {
            return *o;
        }
        if o.is_empty() {
            return *self;
        }
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        let r = self.right().max(o.right());
        let b = self.bottom().max(o.bottom());
        Rect::new(x, y, (r - x) as u32, (b - y) as u32)
    }

    pub fn intersect(&self, o: &Rect) -> Option<Rect> {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let r = self.right().min(o.right());
        let b = self.bottom().min(o.bottom());
        (r > x && b > y).then(|| Rect::new(x, y, (r - x) as u32, (b - y) as u32))
    }

    pub fn intersects(&self, o: &Rect) -> bool {
        self.intersect(o).is_some()
    }

    /// Clip to an image of `w` x `h`.
    pub fn clip(&self, w: u32, h: u32) -> Option<Rect> {
        self.intersect(&Rect::new(0, 0, w, h))
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// Scale coordinates by a factor (for analysis on downscaled frames).
    /// Rounds outward so that the scaled rectangle never shrinks.
    pub fn scale(&self, f: f32) -> Rect {
        Rect::from_corners(
            self.x as f32 * f,
            self.y as f32 * f,
            self.right() as f32 * f,
            self.bottom() as f32 * f,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basics() {
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(5, 5, 10, 10);
        assert_eq!(a.union(&b), Rect::new(0, 0, 15, 15));
        assert_eq!(a.intersect(&b), Some(Rect::new(5, 5, 5, 5)));
        assert_eq!(
            Rect::new(-5, -5, 10, 10).clip(100, 100),
            Some(Rect::new(0, 0, 5, 5))
        );
        assert_eq!(Rect::new(1, 1, 3, 3).scale(2.0), Rect::new(2, 2, 6, 6));
    }
}
