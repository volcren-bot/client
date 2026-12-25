use super::*;

pub const NO_COLOUR: i32 = 12_345_678;
const NO_TEXTURE: i32 = -1;
const TEXTURE_ARG: u64 = 0x38;
const COLOURS_ARG: u64 = 0x40;
const MAX_FUNCTION: u32 = 0x1000;
pub const MAX_MODEL: usize = 0x100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ground {
    pub flat: u32,
    pub shaped: u32,
    pub colours: u32,
    pub texture: u32,
}

fn compares_with(i: &Instruction, value: i32) -> bool {
    i.mnemonic() == Mnemonic::Cmp
        && i.op0_kind() == OpKind::Register
        && i.op0_register().size() == 4
        && imm32(i) == Some(value as u32)
}

fn frame_size(instrs: &[Instruction]) -> Option<u64> {
    let mut size = 0;
    for i in instrs {
        match i.mnemonic() {
            Mnemonic::Push => size += 8,
            Mnemonic::Sub if i.op0_register() == Register::RSP => {
                return Some(size + immediate(i)?);
            }
            _ => {}
        }
    }
    None
}

fn takes_texture_and_colours(pe: &Pe, flat: u32) -> bool {
    let instrs = whole_function(pe, flat, MAX_FUNCTION);
    let Some(frame) = frame_size(&instrs) else {
        return false;
    };
    let loads = |argument: u64, size: usize| {
        move |i: &&Instruction| {
            load_from(i, Register::RSP) == Some((frame + argument) as u32)
                && i.op0_register().size() == size
        }
    };
    let texture = instrs.windows(2).any(|w| {
        loads(TEXTURE_ARG, 4)(&&w[0])
            && compares_with(&w[1], NO_TEXTURE)
            && w[0].op0_register() == w[1].op0_register()
    });
    let colours = instrs
        .iter()
        .find(loads(COLOURS_ARG, 8))
        .is_some_and(|load| {
            instrs.iter().any(|i| {
                i.memory_base() == load.op0_register()
                    && i.memory_index() != Register::None
                    && i.memory_index_scale() == 4
            })
        });
    texture && colours && instrs.iter().any(|i| compares_with(i, NO_COLOUR))
}

fn texture_field(pe: &Pe, getter: u32) -> Option<u32> {
    let instrs = whole_function(pe, getter, 0x80);
    let this = instrs
        .iter()
        .find(|i| {
            i.mnemonic() == Mnemonic::Mov
                && i.op0_kind() == OpKind::Register
                && i.op1_kind() == OpKind::Register
                && i.op1_register() == Register::RCX
        })
        .map_or(Register::RCX, Instruction::op0_register);
    instrs
        .iter()
        .any(|i| i.op0_register() == Register::EAX && imm32(i) == Some(NO_TEXTURE as u32))
        .then(|| {
            instrs
                .iter()
                .filter(|i| i.op0_register() == Register::EAX)
                .filter_map(|i| load_from(i, this))
                .max()
        })?
}

fn model_fields(pe: &Pe, shaped: u32) -> Option<(u32, u32)> {
    let instrs = whole_function(pe, shaped, MAX_FUNCTION);
    let model = instrs
        .iter()
        .take(16)
        .find(|i| {
            i.mnemonic() == Mnemonic::Mov
                && i.op0_kind() == OpKind::Register
                && i.op1_kind() == OpKind::Register
                && i.op1_register() == Register::R8
        })?
        .op0_register();
    let compared = instrs.iter().position(|i| compares_with(i, NO_COLOUR))?;
    let [.., pointer, colour] = &instrs[..compared] else {
        return None;
    };
    let colours = load_from(pointer, model)?;
    (colour.op0_register() == instrs[compared].op0_register()
        && colour.memory_base() == pointer.op0_register())
    .then_some(())?;
    let getter = instrs[..compared].iter().rev().find_map(call_target)?;
    let texture = texture_field(pe, getter)?;
    let reads_no_further = instrs
        .iter()
        .filter(|i| i.memory_base() == model)
        .all(|i| i.memory_displacement64() <= texture as u64);
    (reads_no_further && colours < texture && texture as usize + 4 <= MAX_MODEL)
        .then_some((colours, texture))
}

pub fn find_ground(pe: &Pe) -> Result<Ground, ScanError> {
    let skips_no_colour: HashSet<u32> = dword_hits(pe, NO_COLOUR as u32)
        .into_iter()
        .filter_map(|site| pe.function_containing(site))
        .filter_map(|(begin, _)| chunk_root(pe, begin))
        .collect();
    let mut found = Vec::new();
    for at in (0..pe.image.len().saturating_sub(0x10)).step_by(8) {
        if pe.in_code(at) {
            continue;
        }
        let (Some(first), Some(second)) = (u64_at(pe.image, at), u64_at(pe.image, at + 8)) else {
            continue;
        };
        for &flat in &skips_no_colour {
            let base = first.wrapping_sub(flat as u64);
            let shaped = second.wrapping_sub(base);
            if base & 0xffff != 0 || base == 0 {
                continue;
            }
            let Some(&shaped) = skips_no_colour.iter().find(|&&f| f as u64 == shaped) else {
                continue;
            };
            if let Some((colours, texture)) =
                model_fields(pe, shaped).filter(|_| takes_texture_and_colours(pe, flat))
            {
                found.push(Ground {
                    flat,
                    shaped,
                    colours,
                    texture,
                });
            }
        }
    }
    one(found)
}
