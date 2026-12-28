use super::{menu::method_at, minimap::draw_function, *};

const HIDDEN_STATES: [u32; 2] = [2, 5];
const DOT_TYPE_ARG: u64 = 0x30;
const ITEM_DOT: u32 = 5;
const NPC_DOT: u32 = 6;
const WALL_COLOUR: u32 = 0xffd8_d8d8;
const DOOR_COLOUR: u32 = 0xffd8_0000;
const MAX_TILE: u64 = 0x400;
const RGB: u32 = 0x00ff_ffff;
const MAX_LAYER: u32 = 0x800;
const MAX_PICTURE: u32 = 0x1000;
const ICONS_HEAD: usize = 16;
const CANVAS_WINDOW: usize = 12;
const STATE_WINDOW: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MinimapDraw {
    pub draw: u32,
    pub state: u32,
    pub icons: u32,
    pub dot: u32,
    pub tile: u32,
    pub sprite: u32,
    pub canvas: u32,
    pub drawn_plane: u32,
    pub overlay_id: u32,
    pub underlay_colour: u32,
    pub overlay_colour: u32,
}

fn hidden_state(instrs: &[Instruction]) -> Option<u32> {
    instrs.iter().enumerate().find_map(|(at, load)| {
        let field = (load.mnemonic() == Mnemonic::Mov && load.op0_register().size() == 4)
            .then(|| field_operand(load, 1))??;
        let window = &instrs[at + 1..(at + 1 + STATE_WINDOW).min(instrs.len())];
        HIDDEN_STATES
            .iter()
            .all(|&state| {
                window.iter().any(|i| {
                    i.mnemonic() == Mnemonic::Cmp
                        && i.op0_register() == load.op0_register()
                        && imm32(i) == Some(state)
                })
            })
            .then_some(field)
    })
}

fn draws_icons(instrs: &[Instruction], zoom: u32) -> bool {
    instrs.iter().take(ICONS_HEAD).any(|i| {
        i.mnemonic() == Mnemonic::Cmp
            && i.op0_kind() == OpKind::Memory
            && i.memory_base() == Register::RCX
            && i.memory_displacement64() == zoom as u64
            && i.op1_kind() == OpKind::Register
    })
}

fn dot_calls(instrs: &[Instruction]) -> impl Iterator<Item = (u32, u32)> + '_ {
    instrs.iter().enumerate().filter_map(|(at, i)| {
        let kind = (i.mnemonic() == Mnemonic::Mov
            && i.op0_kind() == OpKind::Memory
            && i.memory_base() == Register::RSP
            && i.memory_displacement64() == DOT_TYPE_ARG)
            .then(|| imm32(i))?
            .filter(|kind| [ITEM_DOT, NPC_DOT].contains(kind))?;
        Some((instrs[at..].iter().find_map(call_target)?, kind))
    })
}

fn dot(layers: &[Vec<Instruction>]) -> Result<u32, ScanError> {
    let drawn: HashSet<(u32, u32)> = layers.iter().flat_map(|layer| dot_calls(layer)).collect();
    one(drawn
        .iter()
        .filter(|&&(target, kind)| kind == ITEM_DOT && drawn.contains(&(target, NPC_DOT)))
        .map(|&(target, _)| target)
        .collect())
}

fn picture(pe: &Pe) -> Result<u32, ScanError> {
    one(functions_with_dword(pe, WALL_COLOUR)
        .into_iter()
        .filter_map(|(begin, _)| chunk_root(pe, begin))
        .filter(|&begin| {
            whole_function(pe, begin, MAX_PICTURE).iter().any(|i| {
                i.mnemonic() == Mnemonic::Mov
                    && i.op0_kind() == OpKind::Register
                    && imm32(i) == Some(DOOR_COLOUR)
            })
        })
        .collect())
}

fn canvas_calls(instrs: &[Instruction]) -> Vec<(u32, u32)> {
    instrs
        .iter()
        .enumerate()
        .filter(|(_, i)| i.mnemonic() == Mnemonic::Call && i.op0_kind() == OpKind::Memory)
        .filter_map(|(at, call)| {
            let canvas = instrs[at.saturating_sub(CANVAS_WINDOW)..at]
                .iter()
                .rev()
                .find(|i| i.op0_register() == Register::RCX)
                .filter(|i| i.mnemonic() == Mnemonic::Lea)
                .and_then(|i| field_operand(i, 1))?;
            Some((canvas, call.memory_displacement64() as u32))
        })
        .collect()
}

fn tile_colours(instrs: &[Instruction]) -> Option<(u32, u32)> {
    let colour = instrs
        .iter()
        .find(|i| i.mnemonic() == Mnemonic::Test && imm32(i) == Some(RGB))?
        .op0_register();
    let underlay = instrs.iter().find(|i| {
        i.mnemonic() == Mnemonic::Mov && i.op0_register() == colour && field_operand(i, 1).is_some()
    })?;
    let field = field_operand(underlay, 1)?;
    instrs
        .iter()
        .any(|i| load_from(i, underlay.memory_base()) == Some(field + 4))
        .then_some((field, field + 4))
}

fn vtable(instrs: &[Instruction], canvas: u32) -> Option<u32> {
    let mut stored = Vec::new();
    for (at, i) in instrs.iter().enumerate() {
        if i.mnemonic() == Mnemonic::Mov
            && i.op1_kind() == OpKind::Register
            && i.op1_register().size() == 8
            && field_operand(i, 0) == Some(canvas)
        {
            stored.extend(
                instrs[..at]
                    .iter()
                    .rev()
                    .find(|p| p.op0_register() == i.op1_register())
                    .and_then(rip_lea),
            );
        }
    }
    stored.dedup();
    (stored.len() > 1).then(|| stored.pop())?
}

fn canvas_method(pe: &Pe, canvas: u32, slot: u32) -> Result<u32, ScanError> {
    let nt = u32_at(pe.image, 0x3c).ok_or(ScanError::InvalidImage)? as usize;
    let base = u64_at(pe.image, nt + 48).ok_or(ScanError::InvalidImage)?;
    let table = one(functions_with_dword(pe, canvas)
        .into_iter()
        .filter_map(|(begin, end)| vtable(&function_instrs(pe, begin, end), canvas))
        .collect())?;
    method_at(pe, base, (table + slot) as usize)
        .map(|method| method as u32)
        .filter(|&method| pe.in_code(method as usize))
        .ok_or(ScanError::NotFound)
}

fn drawn_plane(pe: &Pe, picture: u32) -> Result<u32, ScanError> {
    let sites = direct_jumps(pe)
        .filter(|&(_, target)| target == picture)
        .map(|(site, _)| site)
        .chain(calls_to(pe, picture));
    one(sites
        .filter_map(|site| {
            let (instrs, at) = site_function(pe, site)?;
            let before = &instrs[..at];
            let compare = before.iter().find(|i| {
                i.mnemonic() == Mnemonic::Cmp
                    && i.op0_kind() == OpKind::Register
                    && field_operand(i, 1).is_some()
            })?;
            let field = field_operand(compare, 1)?;
            before
                .iter()
                .any(|i| {
                    dword_store(i, compare.memory_base())
                        && i.memory_displacement64() == field as u64
                        && i.op1_register() == compare.op0_register()
                })
                .then_some(field)
        })
        .collect())
}

fn overlay_id(pe: &Pe, tile_paint: u32, tile_model: u32) -> Result<u32, ScanError> {
    one(functions_with_dword(pe, tile_model)
        .into_iter()
        .flat_map(|(begin, end)| {
            let instrs = function_instrs(pe, begin, end);
            let slot = |base: Register, field: u32| {
                instrs.iter().any(|i| {
                    i.mnemonic() == Mnemonic::Lea
                        && i.memory_base() == base
                        && i.memory_displacement64() == field as u64
                })
            };
            instrs
                .windows(3)
                .filter_map(|run| {
                    let base = run[0].memory_base();
                    let field = run[0].memory_displacement64();
                    (dword_store(&run[0], base)
                        && dword_store(&run[1], base)
                        && run[2].mnemonic() == Mnemonic::Test
                        && run[2].op0_register() == run[1].op1_register()
                        && (tile_model as u64..MAX_TILE).contains(&field)
                        && run[1].memory_displacement64() == field + 4
                        && slot(base, tile_paint)
                        && slot(base, tile_model))
                    .then(|| field as u32 + 4)
                })
                .collect::<Vec<_>>()
        })
        .collect())
}

pub fn find_minimap_draw(
    pe: &Pe,
    zoom: u32,
    tile_paint: u32,
    tile_model: u32,
) -> Result<MinimapDraw, ScanError> {
    let draw = draw_function(pe)?;
    let instrs = whole_function(pe, draw, MAX_PICTURE);
    let state = hidden_state(&instrs).ok_or(ScanError::NotFound)?;
    let targets: Vec<u32> = calls(&instrs).map(|(_, target)| target).collect();
    let layers: Vec<Vec<Instruction>> = targets
        .iter()
        .map(|&target| whole_function(pe, target, MAX_LAYER))
        .collect();
    let icons = one(targets
        .iter()
        .zip(&layers)
        .filter(|(_, layer)| draws_icons(layer, zoom))
        .map(|(&target, _)| target)
        .collect())?;
    let dot = dot(&layers)?;

    let picture = picture(pe)?;
    let parts: Vec<(u32, Vec<Instruction>)> = calls(&whole_function(pe, picture, MAX_PICTURE))
        .map(|(_, target)| (target, whole_function(pe, target, MAX_PICTURE)))
        .collect();
    let (canvas, slot) = one(parts
        .iter()
        .flat_map(|(_, part)| canvas_calls(part))
        .collect())?;
    let (tile, (underlay_colour, overlay_colour)) = one(parts
        .iter()
        .filter_map(|(target, part)| Some((*target, tile_colours(part)?)))
        .collect())?;
    Ok(MinimapDraw {
        draw,
        state,
        icons,
        dot,
        tile,
        sprite: canvas_method(pe, canvas, slot)?,
        canvas,
        drawn_plane: drawn_plane(pe, picture)?,
        overlay_id: overlay_id(pe, tile_paint, tile_model)?,
        underlay_colour,
        overlay_colour,
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{for_each_archived_build, found};
    use super::*;

    #[test]
    fn finds_minimap_draw_in_archived_builds() {
        for_each_archived_build(|build, pe| {
            let game_state = found("game state", build, find_game_state(pe));
            let client = found("client", build, find_client(pe, game_state));
            let zoom = found("minimap", build, find_minimap(pe, client)).zoom;
            let rule = found(
                "minimap draw",
                build,
                find_minimap_draw(pe, zoom, 0x128, 0x130),
            );
            if build.to_string_lossy().contains("osclient-243.1") {
                println!("{rule:x?}");
            }
        });
    }
}
