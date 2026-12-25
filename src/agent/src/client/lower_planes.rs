use std::sync::OnceLock;

use ipc::{
    read::{self, Memory},
    state::{part, Layout},
};

use super::own::OwnMemory;

const PLANES: std::ops::Range<i32> = 0..4;

static LOWEST_PLANE: OnceLock<u32> = OnceLock::new();

pub fn set_rule(lowest_plane: u32) {
    let _ = LOWEST_PLANE.set(lowest_plane);
}

pub fn available(layout: &Layout) -> bool {
    LOWEST_PLANE.get().is_some() && layout.has(part::PROJECTION)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Raised {
    field: u64,
    original: i32,
    written: i32,
}

#[derive(Default)]
pub struct LowerPlanes(Option<Raised>);

impl LowerPlanes {
    pub fn shown(&self) -> bool {
        self.0.is_none()
    }

    pub fn forget(&mut self) {
        self.0 = None;
    }

    pub fn apply(&mut self, layout: &Layout, hide: bool) {
        if !hide && self.shown() {
            return;
        }
        if let Some((field, plane)) = top_scene(layout) {
            self.update(field, hide.then_some(plane));
        }
    }

    fn update(&mut self, field: u64, plane: Option<i32>) {
        let memory = OwnMemory;
        let Some(current) = memory.i32(field) else {
            return;
        };
        let original = match self.0 {
            Some(raised) if raised.field == field && raised.written == current => raised.original,
            _ => current,
        };
        let wanted = plane.map_or(original, |plane| plane.max(original));
        if wanted != current && !memory.write(field, &wanted.to_le_bytes()) {
            return;
        }
        self.0 = (wanted != original).then_some(Raised {
            field,
            original,
            written: wanted,
        });
    }
}

fn top_scene(layout: &Layout) -> Option<(u64, i32)> {
    let memory = OwnMemory;
    let lowest_plane = LOWEST_PLANE.get().filter(|_| available(layout))?;
    let client = read::client(&memory, layout)?;
    let projection = &layout.projection;
    let view = memory.ptr(client + projection.top_world_view as u64)?;
    let scene = memory.ptr(view + projection.scene as u64)?;
    let plane = memory.i32(view + projection.plane as u64)?;
    PLANES
        .contains(&plane)
        .then_some((scene + *lowest_plane as u64, plane))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(value: &i32) -> u64 {
        std::ptr::from_ref(value) as u64
    }

    fn read(value: &i32) -> i32 {
        OwnMemory.i32(at(value)).unwrap()
    }

    #[test]
    fn the_scene_starts_at_the_players_plane_until_it_is_shown_again() {
        let field = Box::new(0);
        let mut lower = LowerPlanes::default();
        for (plane, starts_at) in [(Some(2), 2), (Some(1), 1), (Some(0), 0), (Some(3), 3)] {
            lower.update(at(&field), plane);
            assert_eq!(read(&field), starts_at);
        }
        assert!(!lower.shown());
        lower.update(at(&field), None);
        assert_eq!(read(&field), 0);
        assert!(lower.shown());
    }

    #[test]
    fn a_plane_the_game_leaves_out_itself_stays_out() {
        let field = Box::new(1);
        let mut lower = LowerPlanes::default();
        lower.update(at(&field), Some(0));
        assert_eq!(read(&field), 1);
        assert!(lower.shown());
        lower.update(at(&field), Some(2));
        lower.update(at(&field), None);
        assert_eq!(read(&field), 1);
    }

    #[test]
    fn a_new_scene_brings_its_own_original() {
        let (first, second) = (Box::new(0), Box::new(1));
        let mut lower = LowerPlanes::default();
        lower.update(at(&first), Some(2));
        lower.update(at(&second), Some(3));
        lower.update(at(&second), None);
        assert_eq!((read(&first), read(&second)), (2, 1));

        let rebuilt = Box::new(0);
        lower.update(at(&rebuilt), Some(2));
        assert!(OwnMemory.write(at(&rebuilt), &(-1i32).to_le_bytes()));
        lower.update(at(&rebuilt), Some(2));
        lower.update(at(&rebuilt), None);
        assert_eq!(read(&rebuilt), -1);
    }
}
