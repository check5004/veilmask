use veilmask_core::Rect;

/// An area the user always wants covered.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixedMask {
    pub rect: Rect,
    /// Size of the frame it was drawn on.
    pub frame: (u32, u32),
}

impl FixedMask {
    /// The area on a frame of another size. Content can keep its place or
    /// move along when a window is resized: both places are covered.
    pub fn on(&self, w: u32, h: u32) -> Rect {
        let (fw, fh) = (
            w as f32 / self.frame.0.max(1) as f32,
            h as f32 / self.frame.1.max(1) as f32,
        );
        let r = self.rect;
        let scaled = Rect::from_corners(
            r.x as f32 * fw,
            r.y as f32 * fh,
            r.right() as f32 * fw,
            r.bottom() as f32 * fh,
        );
        r.union(&scaled)
    }
}
