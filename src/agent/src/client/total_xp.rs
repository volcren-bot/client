use std::{
    panic::catch_unwind,
    sync::{
        atomic::{AtomicBool, AtomicI64, Ordering},
        OnceLock,
    },
    time::{SystemTime, UNIX_EPOCH},
};

use ipc::{
    read::{self, short_string, Memory},
    state::{part, Layout},
};
use retour::GenericDetour;

use super::{
    detour,
    offsets::ComponentInvalidate,
    own::{note_game_thread, OwnMemory, LAYOUT},
    unload::HookCall,
};

const XP_COUNTER: i32 = 122 << 16 | 10;
const MAX_TEXT: u64 = 4096;

static ENABLED: AtomicBool = AtomicBool::new(false);
static OFFSET: AtomicI64 = AtomicI64::new(0);

type Invalidate = unsafe extern "system" fn(u64, u64) -> usize;

static HOOK: OnceLock<(GenericDetour<Invalidate>, ComponentInvalidate)> = OnceLock::new();

fn commas(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() * 4 / 3 + 1);
    if n < 0 {
        out.push('-');
    }
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn find_number(text: &[u8], number: &[u8]) -> Option<usize> {
    let part_of_number = |b: u8| b.is_ascii_digit() || b == b',';
    (0..=text.len().checked_sub(number.len())?).find(|&at| {
        text[at..at + number.len()] == *number
            && (at == 0 || !part_of_number(text[at - 1]))
            && text
                .get(at + number.len())
                .is_none_or(|&b| !part_of_number(b))
    })
}

fn replace_total(text: &[u8], from: i64, to: i64) -> Option<Vec<u8>> {
    let (from, to) = (commas(from), commas(to));
    let at = find_number(text, from.as_bytes())?;
    let mut out = Vec::with_capacity(text.len() + to.len());
    out.extend_from_slice(&text[..at]);
    out.extend_from_slice(to.as_bytes());
    out.extend_from_slice(&text[at + from.len()..]);
    Some(out)
}

fn real_total(memory: &impl Memory, layout: &Layout) -> Option<i64> {
    if !layout.has(part::SKILLS) {
        return None;
    }
    let client = read::client(memory, layout)?;
    let xp = memory.i32s(
        client + layout.skills.xp as u64,
        layout.skills.count as usize,
    )?;
    Some(xp.iter().map(|&x| x.max(0) as i64).sum())
}

fn swap(memory: &impl Memory, text: u64, from: i64, to: i64) -> bool {
    let mut string = [0u8; 24];
    if from == to || !memory.read(text, &mut string) {
        return false;
    }
    if string[23] & 0x80 == 0 {
        let Some(len) = 23usize.checked_sub(string[23] as usize) else {
            return false;
        };
        let new = replace_total(&string[..len], from, to).and_then(|new| short_string(&new));
        return new.is_some_and(|new| memory.write(text, &new));
    }
    let data = u64::from_le_bytes(string[0..8].try_into().unwrap());
    let len = u64::from_le_bytes(string[8..16].try_into().unwrap());
    let (from_text, to_text) = (commas(from), commas(to));
    if len > MAX_TEXT || from_text.len() != to_text.len() {
        return false;
    }
    let mut bytes = vec![0u8; len as usize];
    if !memory.read(data, &mut bytes) {
        return false;
    }
    find_number(&bytes, from_text.as_bytes())
        .is_some_and(|at| memory.write(data + at as u64, to_text.as_bytes()))
}

pub unsafe fn hook(module_base: u64, rule: ComponentInvalidate) {
    if HOOK.get().is_some() {
        return;
    }
    let Some(created) = detour::create::<Invalidate>(
        module_base + rule.function as u64,
        invalidated,
        "component invalidation",
    ) else {
        return;
    };
    let (hooked, _) = HOOK.get_or_init(|| (created, rule));
    detour::enable(
        hooked,
        "component invalidation hook",
        "Component invalidation hooked",
    );
}

pub unsafe fn unhook() {
    detour::disable(
        HOOK.get().map(|(detour, _)| detour),
        "component invalidation hook",
        Some("Component invalidation unhooked"),
    );
}

unsafe extern "system" fn invalidated(client: u64, holder: u64) -> usize {
    let _call = HookCall::enter();
    let (detour, rule) = HOOK.get().unwrap();
    let result = detour.call(client, holder);
    note_game_thread();
    if ENABLED.load(Ordering::Acquire) {
        let _ = catch_unwind(|| show_offset(holder, rule));
    }
    result
}

fn show_offset(holder: u64, rule: &ComponentInvalidate) {
    let memory = OwnMemory;
    if let (Some(layout), Some(component)) = (
        LAYOUT.get(),
        memory.ptr(holder + rule.holder_component as u64),
    ) {
        if let Some(total) = real_total(&memory, layout) {
            let shown = total + offset_for(total);
            swap(&memory, component + rule.text as u64, total, shown);
        }
    }
}

fn random_offset(real: i64, seed: u64) -> i64 {
    let mut state = seed | 1;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let digits = |n: i64| n.max(0).to_string().len();
    let mut offset = 0;
    for _ in 0..64 {
        let fraction = 0.05 + (next() % 10_000) as f64 / 10_000.0 * 0.25;
        let size = ((real as f64 * fraction) as i64).max(1_000);
        offset = if next() % 2 == 0 { size } else { -size };
        if real + offset <= 0 {
            offset = size;
        }
        if digits(real + offset) == digits(real) {
            break;
        }
    }
    offset
}

fn offset_for(total: i64) -> i64 {
    let offset = OFFSET.load(Ordering::Relaxed);
    if offset != 0 && total + offset > 0 {
        return offset;
    }
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |now| now.as_nanos() as u64);
    let offset = random_offset(total, seed);
    OFFSET.store(offset, Ordering::Relaxed);
    offset
}

pub fn available() -> bool {
    HOOK.get().is_some_and(|(detour, _)| detour.is_enabled())
}

pub fn faked() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn fake(on: bool) {
    if on == faked() || on && !available() {
        return;
    }
    let memory = OwnMemory;
    let total = LAYOUT.get().and_then(|layout| real_total(&memory, layout));
    let shown = if on {
        0
    } else {
        OFFSET.load(Ordering::Relaxed)
    };
    OFFSET.store(0, Ordering::Relaxed);
    ENABLED.store(on, Ordering::Release);
    if let Some(total) = total {
        let wanted = if on { offset_for(total) } else { 0 };
        redraw_counter(&memory, total + shown, total + wanted);
    }
}

fn redraw_counter(memory: &impl Memory, from: i64, to: i64) -> Option<()> {
    let layout = LAYOUT.get().filter(|layout| layout.has(part::INTERFACES))?;
    let (detour, rule) = HOOK.get().filter(|(detour, _)| detour.is_enabled())?;
    let client = read::client(memory, layout)?;
    let component = read::component(memory, &layout.interfaces, client, XP_COUNTER)?;
    let slot = rule.holder_component as usize / 8;
    if swap(memory, component + rule.text as u64, from, to)
        && rule.holder_component.is_multiple_of(8)
        && slot < 4
    {
        let mut holder = [0u64; 4];
        holder[slot] = component;
        unsafe { detour.call(client, holder.as_ptr() as u64) };
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_random_offset_stays_in_range() {
        for real in [0i64, 54_321, 6_019_725, 509_552_478] {
            for seed in 1..500 {
                let offset = random_offset(real, seed);
                let size = offset.abs();
                assert!(real + offset > 0 && size >= 1_000, "{real} {offset}");
                assert!(
                    size as f64 <= (real as f64 * 0.3).max(1_000.0) + 1.0,
                    "{real} {offset}"
                );
            }
        }
        assert_eq!(
            (6_019_725 + random_offset(6_019_725, 7)).to_string().len(),
            7
        );
    }

    #[test]
    fn formats_like_the_scripts() {
        assert_eq!(commas(0), "0");
        assert_eq!(commas(999), "999");
        assert_eq!(commas(6_019_725), "6,019,725");
        assert_eq!(commas(509_552_478), "509,552,478");
        assert_eq!(commas(1_000_000_000), "1,000,000,000");
        assert_eq!(commas(-1_234), "-1,234");
    }

    #[test]
    fn replaces_the_whole_number_only() {
        assert_eq!(
            replace_total(b"6,019,725", 6_019_725, 7_123_456).unwrap(),
            b"7,123,456"
        );
        assert_eq!(
            replace_total(
                b"Total XP: <col=ffffff>6,019,725</col>",
                6_019_725,
                7_123_456
            )
            .unwrap(),
            b"Total XP: <col=ffffff>7,123,456</col>"
        );
        assert_eq!(replace_total(b"16,019,725", 6_019_725, 7_123_456), None);
        assert_eq!(replace_total(b"6,019,7250", 6_019_725, 7_123_456), None);
        assert_eq!(replace_total(b"Attack", 6_019_725, 7_123_456), None);
        assert_eq!(
            replace_total(b"999,999", 999_999, 1_000_001).unwrap(),
            b"1,000,001"
        );
    }
}
