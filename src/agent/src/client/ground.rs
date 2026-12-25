use std::sync::OnceLock;

use retour::GenericDetour;

use super::{
    detour,
    hider::{self, hide},
    offsets::{Ground, MAX_GROUND_MODEL, NO_COLOUR},
    unload::HookCall,
};

type Flat = unsafe extern "system" fn(u64, u64, i32, u64, i32, i32, i32, *const i32, i32, u8);
type Shaped =
    unsafe extern "system" fn(u64, u64, *const u8, i32, u64, u64, u64, u64, u64, i32, i32, u8);

const NO_TEXTURE: i32 = -1;
const TRIANGLE_SIZE: u64 = 12;
const MAX_TRIANGLES: usize = 64;

static COLOURLESS: [i32; 3 * MAX_TRIANGLES] = [NO_COLOUR; 3 * MAX_TRIANGLES];
static FLAT: OnceLock<GenericDetour<Flat>> = OnceLock::new();
static SHAPED: OnceLock<GenericDetour<Shaped>> = OnceLock::new();
static FIELDS: OnceLock<Fields> = OnceLock::new();

#[derive(Clone, Copy)]
struct Fields {
    colours: usize,
    texture: usize,
    triangles: usize,
}

#[repr(C, align(16))]
struct Model([u8; MAX_GROUND_MODEL]);

impl Fields {
    unsafe fn colourless(&self, model: *const u8) -> Option<Model> {
        let mut copy = Model([0; MAX_GROUND_MODEL]);
        let size = self.texture + 4;
        std::ptr::copy_nonoverlapping(model, copy.0.as_mut_ptr(), size);
        let pointer = |at: usize| {
            let bytes = copy.0.get(at..at + 8)?;
            Some(u64::from_le_bytes(bytes.try_into().ok()?))
        };
        let triangles = pointer(self.triangles + 8)?.checked_sub(pointer(self.triangles)?)?;
        if triangles > MAX_TRIANGLES as u64 * TRIANGLE_SIZE {
            return None;
        }
        let colours = COLOURLESS.as_ptr() as u64;
        copy.0[self.colours..self.colours + 8].copy_from_slice(&colours.to_le_bytes());
        copy.0[self.texture..size].copy_from_slice(&NO_TEXTURE.to_le_bytes());
        Some(copy)
    }
}

fn hidden() -> bool {
    hider::mask() & hide::GROUND != 0
}

pub fn available() -> bool {
    FLAT.get().is_some_and(GenericDetour::is_enabled)
        && SHAPED.get().is_some_and(GenericDetour::is_enabled)
}

pub unsafe fn hook(module_base: u64, rule: Ground, triangles: u32) {
    let (Some(flat_detour), Some(shaped_detour)) = (
        detour::create::<Flat>(module_base + rule.flat as u64, flat, "flat ground draw"),
        detour::create::<Shaped>(
            module_base + rule.shaped as u64,
            shaped,
            "shaped ground draw",
        ),
    ) else {
        return;
    };
    let _ = FIELDS.set(Fields {
        colours: rule.colours as usize,
        texture: rule.texture as usize,
        triangles: triangles as usize,
    });
    detour::enable_both(
        FLAT.get_or_init(|| flat_detour),
        SHAPED.get_or_init(|| shaped_detour),
        "ground draw",
        "Ground draw hooked",
    );
}

pub unsafe fn unhook() {
    detour::disable(FLAT.get(), "flat ground draw hook", None);
    detour::disable(SHAPED.get(), "shaped ground draw hook", None);
}

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn flat(
    renderer: u64,
    scene: u64,
    plane: i32,
    geometry: u64,
    x: i32,
    y: i32,
    texture: i32,
    colours: *const i32,
    alpha: i32,
    flag: u8,
) {
    let _call = HookCall::enter();
    let (texture, colours) = if hidden() {
        (NO_TEXTURE, COLOURLESS.as_ptr())
    } else {
        (texture, colours)
    };
    FLAT.get().unwrap().call(
        renderer, scene, plane, geometry, x, y, texture, colours, alpha, flag,
    );
}

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn shaped(
    renderer: u64,
    scene: u64,
    model: *const u8,
    plane: i32,
    screen_x: u64,
    screen_y: u64,
    view_x: u64,
    view_y: u64,
    view_z: u64,
    x: i32,
    y: i32,
    flag: u8,
) {
    let _call = HookCall::enter();
    let copy = FIELDS
        .get()
        .filter(|_| hidden())
        .and_then(|fields| fields.colourless(model));
    let model = copy.as_ref().map_or(model, |copy| copy.0.as_ptr());
    SHAPED.get().unwrap().call(
        renderer, scene, model, plane, screen_x, screen_y, view_x, view_y, view_z, x, y, flag,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELDS: Fields = Fields {
        colours: 0x38,
        texture: 0x7c,
        triangles: 0x50,
    };

    fn model(triangles: u64) -> [u8; 0x80] {
        let mut model = [7; 0x80];
        model[0x50..0x58].copy_from_slice(&0x1000u64.to_le_bytes());
        model[0x58..0x60].copy_from_slice(&(0x1000 + triangles * TRIANGLE_SIZE).to_le_bytes());
        model
    }

    #[test]
    fn a_colourless_copy_changes_only_colours_and_texture() {
        let original = model(6);
        let copy = unsafe { FIELDS.colourless(original.as_ptr()) }.unwrap().0;
        assert_eq!(copy[..0x38], original[..0x38]);
        assert_eq!(copy[0x40..0x7c], original[0x40..0x7c]);
        assert_eq!(copy[0x38..0x40], (COLOURLESS.as_ptr() as u64).to_le_bytes());
        assert_eq!(copy[0x7c..0x80], NO_TEXTURE.to_le_bytes());
    }

    #[test]
    fn a_model_with_too_many_triangles_is_left_alone() {
        let most = MAX_TRIANGLES as u64;
        assert!(unsafe { FIELDS.colourless(model(most).as_ptr()) }.is_some());
        assert!(unsafe { FIELDS.colourless(model(most + 1).as_ptr()) }.is_none());
    }
}
