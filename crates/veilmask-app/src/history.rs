//! Undo / redo for the editor state that is not text (text fields have their
//! own undo inside egui).
//!
//! Instead of recording each edit, the app captures a snapshot of the
//! editable state after every frame. When it differs from the last committed
//! snapshot (and no mouse gesture is in progress, so one drag = one step),
//! the old snapshot goes onto the undo stack.

use crate::items::{Content, ImageMask, Item};
use veilmask_core::Profile;
use veilmask_video::ManualMask;

#[derive(Debug, Clone, PartialEq)]
pub enum ItemState {
    Image(Vec<ImageMask>),
    Video(Vec<ManualMask>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub profile: Profile,
    /// Margin around automatic masks, in percent of the line height.
    pub padding: u32,
    pub items: Vec<(u64, ItemState)>,
}

impl Snapshot {
    pub fn capture(profile: &Profile, padding: u32, items: &[Item]) -> Snapshot {
        Snapshot {
            profile: profile.clone(),
            padding,
            items: items
                .iter()
                .filter_map(|i| match &i.content {
                    Content::Image(im) => Some((i.id, ItemState::Image(im.masks.clone()))),
                    Content::Video(v) => Some((i.id, ItemState::Video(v.manual.clone()))),
                    Content::Text(_) => None,
                })
                .collect(),
        }
    }

    /// Write this snapshot back into the app state. Items that no longer
    /// exist are ignored.
    pub fn apply(&self, profile: &mut Profile, padding: &mut u32, items: &mut [Item]) {
        *profile = self.profile.clone();
        *padding = self.padding;
        for (id, st) in &self.items {
            let Some(item) = items.iter_mut().find(|i| i.id == *id) else {
                continue;
            };
            match (&mut item.content, st) {
                (Content::Image(im), ItemState::Image(m)) => im.masks = m.clone(),
                (Content::Video(v), ItemState::Video(m)) => v.manual = m.clone(),
                _ => {}
            }
        }
    }
}

const MAX_STEPS: usize = 200;

#[derive(Default)]
pub struct History {
    committed: Option<Snapshot>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Next capture becomes the base without creating an undo step
    /// (used after automatic changes such as OCR results).
    rebase: bool,
}

impl History {
    pub fn rebase(&mut self) {
        self.rebase = true;
    }

    /// Call once per frame after the UI has run.
    pub fn observe(&mut self, now: Snapshot, gesture_active: bool) {
        if gesture_active {
            return;
        }
        match &self.committed {
            None => self.committed = Some(now),
            Some(_) if self.rebase => {
                self.committed = Some(now);
                self.rebase = false;
            }
            Some(c) if *c != now => {
                let old = self.committed.replace(now).expect("committed");
                self.undo.push(old);
                if self.undo.len() > MAX_STEPS {
                    self.undo.remove(0);
                }
                self.redo.clear();
            }
            Some(_) => {}
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Snapshot to restore, if any.
    pub fn undo(&mut self) -> Option<Snapshot> {
        let prev = self.undo.pop()?;
        if let Some(c) = self.committed.replace(prev.clone()) {
            self.redo.push(c);
        }
        Some(prev)
    }

    pub fn redo(&mut self) -> Option<Snapshot> {
        let next = self.redo.pop()?;
        if let Some(c) = self.committed.replace(next.clone()) {
            self.undo.push(c);
        }
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(n: usize) -> Snapshot {
        let mut p = Profile::all_classes();
        p.name = format!("p{n}");
        Snapshot {
            profile: p,
            padding: 25,
            items: vec![],
        }
    }

    #[test]
    fn undo_redo_roundtrip() {
        let mut h = History::default();
        h.observe(snap(0), false);
        h.observe(snap(1), false);
        h.observe(snap(2), false);
        assert_eq!(h.undo().unwrap(), snap(1));
        assert_eq!(h.undo().unwrap(), snap(0));
        assert!(h.undo().is_none());
        assert_eq!(h.redo().unwrap(), snap(1));
        // A new edit clears redo.
        h.observe(snap(3), false);
        assert!(!h.can_redo());
        assert_eq!(h.undo().unwrap(), snap(1));
    }

    #[test]
    fn gesture_is_one_step() {
        let mut h = History::default();
        h.observe(snap(0), false);
        h.observe(snap(1), true);
        h.observe(snap(2), true);
        h.observe(snap(3), false);
        assert_eq!(h.undo().unwrap(), snap(0));
        assert!(!h.can_undo());
    }

    #[test]
    fn rebase_does_not_record() {
        let mut h = History::default();
        h.observe(snap(0), false);
        h.rebase();
        h.observe(snap(1), false);
        assert!(!h.can_undo());
    }
}
