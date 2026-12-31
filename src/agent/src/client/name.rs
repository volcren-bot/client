use std::{
    ffi::c_void,
    panic::catch_unwind,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard, OnceLock, PoisonError,
    },
};

use decode::state::display_name;
use ipc::{
    read::{client, local_name_object, short_string, short_string_text, Memory, NAME_CLEAN},
    state::Layout,
};
use retour::GenericDetour;

use super::{
    detour,
    offsets::AppearanceDecoder,
    own::{note_game_thread, OwnMemory, LAYOUT},
    unload::HookCall,
};

pub const LONGEST: usize = 23;

const HIDDEN: &str = "Hidden";
const NOT_FOUND: &str = "Not found in this client version.";
const LOGGED_OUT: &str = "Log in to set a name.";
const OTHER_ACCOUNT: &str = "Shows on the account it was set for.";
const TOO_LONG: &str = "Too long: a space counts as two letters.";
const LONG_REAL_NAME: &str = "This account's name can't be replaced.";

#[derive(Clone, Copy)]
struct Kept {
    display: [u8; 24],
    account: [u8; 24],
    real: Option<[u8; 24]>,
}

struct Keeper {
    kept: Option<Kept>,
    typed: String,
    problem: Option<&'static str>,
}

static KEEPER: Mutex<Keeper> = Mutex::new(Keeper {
    kept: None,
    typed: String::new(),
    problem: None,
});
static ACTIVE: AtomicBool = AtomicBool::new(false);

type Decode = unsafe extern "system" fn(*mut c_void, *mut c_void) -> usize;

static DECODER: OnceLock<(GenericDetour<Decode>, u32)> = OnceLock::new();

fn text(string: &[u8; 24]) -> &[u8] {
    short_string_text(string).unwrap_or(&[])
}

fn names(memory: &impl Memory, object: u64) -> Option<([u8; 24], [u8; 24])> {
    let mut display = [0u8; 24];
    let mut clean = [0u8; 24];
    (memory.read(object, &mut display) && memory.read(object + NAME_CLEAN, &mut clean))
        .then_some((display, clean))
}

pub unsafe fn hook_decoder(module_base: u64, decoder: AppearanceDecoder) {
    if DECODER.get().is_some() {
        return;
    }
    let Some(created) = detour::create::<Decode>(
        module_base + decoder.function as u64,
        decoded,
        "appearance decoder",
    ) else {
        return;
    };
    let (hooked, _) = DECODER.get_or_init(|| (created, decoder.actor_id));
    detour::enable(
        hooked,
        "appearance decoder hook",
        "Appearance decoder hooked",
    );
}

pub unsafe fn unhook_decoder() {
    detour::disable(
        DECODER.get().map(|(detour, _)| detour),
        "appearance decoder hook",
        Some("Appearance decoder unhooked"),
    );
}

unsafe extern "system" fn decoded(player: *mut c_void, buffer: *mut c_void) -> usize {
    let _call = HookCall::enter();
    let (detour, actor_id) = DECODER.get().unwrap();
    let result = detour.call(player, buffer);
    note_game_thread();
    if ACTIVE.load(Ordering::Acquire) {
        let (player, actor_id) = (player as u64, *actor_id);
        let _ = catch_unwind(|| on_appearance(player, actor_id));
    }
    result
}

fn on_appearance(player: u64, actor_id: u32) {
    let (Some(layout), Ok(mut keeper)) = (LAYOUT.get(), KEEPER.lock()) else {
        return;
    };
    let Some(kept) = keeper.kept else { return };
    let memory = OwnMemory;
    let local = client(&memory, layout)
        .and_then(|client| memory.i32(client + layout.player.player_index as u64));
    if local.is_none() || memory.i32(player + actor_id as u64) != local {
        return;
    }
    let Some(object) = memory.ptr(player + layout.world.player_name as u64) else {
        return;
    };
    apply(&mut keeper, &memory, object, &kept, Some(kept.display));
}

fn keeper() -> MutexGuard<'static, Keeper> {
    KEEPER.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn unless_hidden() -> Option<String> {
    let layout = LAYOUT.get()?;
    let object = local_name_object(&OwnMemory, layout)?;
    let (_, account) = names(&OwnMemory, object)?;
    if hides(keeper().kept.as_ref(), &account) {
        return Some(HIDDEN.into());
    }
    display_name(&OwnMemory, layout)
}

fn hides(kept: Option<&Kept>, account: &[u8; 24]) -> bool {
    kept.is_some_and(|kept| text(&kept.account) == text(account))
}

pub fn typed() -> String {
    keeper().typed.clone()
}

pub fn problem() -> Option<&'static str> {
    let keeper = keeper();
    let other_account = || {
        let kept = keeper.kept?;
        let object = local_name_object(&OwnMemory, LAYOUT.get()?)?;
        let (_, clean) = names(&OwnMemory, object)?;
        (text(&clean) != text(&kept.account)).then_some(OTHER_ACCOUNT)
    };
    keeper.problem.or_else(other_account)
}

pub fn set(name: &str) {
    let mut keeper = keeper();
    keeper.typed = name.to_owned();
    keeper.problem = keep(&mut keeper, name.trim()).err();
}

pub fn reset() {
    set("");
}

fn keep(keeper: &mut Keeper, name: &str) -> Result<(), &'static str> {
    let memory = OwnMemory;
    let layout = LAYOUT.get().ok_or(NOT_FOUND)?;
    if name.is_empty() {
        ACTIVE.store(false, Ordering::Release);
        restore(keeper, &memory, layout);
        return Ok(());
    }
    if !DECODER.get().is_some_and(|(detour, _)| detour.is_enabled()) {
        return Err(NOT_FOUND);
    }
    let display = short_string(name.replace(' ', "\u{a0}").as_bytes()).ok_or(TOO_LONG)?;
    let object = local_name_object(&memory, layout).ok_or(LOGGED_OUT)?;
    let (_, account) = names(&memory, object).ok_or(LOGGED_OUT)?;
    if short_string_text(&account).is_none() {
        return Err(LONG_REAL_NAME);
    }
    let previous = keeper
        .kept
        .filter(|kept| text(&kept.account) == text(&account));
    let kept = Kept {
        display,
        account,
        real: previous.and_then(|previous| previous.real),
    };
    keeper.kept = Some(kept);
    ACTIVE.store(true, Ordering::Release);
    keeper.problem = None;
    let shown = previous.map(|previous| previous.display);
    apply(keeper, &memory, object, &kept, shown);
    keeper.problem.map_or(Ok(()), Err)
}

fn apply(
    keeper: &mut Keeper,
    memory: &impl Memory,
    object: u64,
    kept: &Kept,
    shown: Option<[u8; 24]>,
) {
    let Some((display, clean)) = names(memory, object) else {
        return;
    };
    if text(&clean) != text(&kept.account) || text(&display) == text(&kept.display) {
        return;
    }
    if short_string_text(&display).is_none() {
        keeper.problem = Some(LONG_REAL_NAME);
        return;
    }
    if !shown.is_some_and(|shown| text(&display) == text(&shown)) {
        if let Some(k) = keeper.kept.as_mut() {
            k.real = Some(display);
        }
    }
    memory.write(object, &kept.display);
}

fn restore(keeper: &mut Keeper, memory: &impl Memory, layout: &Layout) {
    let Some(kept) = keeper.kept.take() else {
        return;
    };
    let Some(real) = kept.real else { return };
    let Some(object) = local_name_object(memory, layout) else {
        return;
    };
    let Some((display, clean)) = names(memory, object) else {
        return;
    };
    if text(&clean) == text(&kept.account) && text(&display) == text(&kept.display) {
        memory.write(object, &real);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replaced_name_is_hidden_only_on_its_own_account() {
        let string = |name: &str| short_string(name.as_bytes()).unwrap();
        let kept = Kept {
            display: string("Someone"),
            account: string("mine"),
            real: None,
        };
        assert!(hides(Some(&kept), &string("mine")));
        assert!(!hides(Some(&kept), &string("other")));
        assert!(!hides(None, &string("mine")));
    }
}
