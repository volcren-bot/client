use std::{
    cell::Cell,
    ffi::c_void,
    panic::{catch_unwind, AssertUnwindSafe},
};

use ipc::{
    read::Memory,
    script_runs::{
        arg_kind, phase, script_runs_memory_name, script_wake_event_name, Log, Run, ARG_COUNT,
    },
};

use super::{
    detour::Hook,
    log::{wake, SharedLog, Tick},
    offsets::{ScriptRuns, ARG_KIND, ARG_SIZE, KIND_INT},
    own::OwnMemory,
    unload::HookCall,
};

const MAX_ARGS: i32 = 4096;

type RunScript = unsafe extern "system" fn(*mut c_void, *mut c_void, i32, i32);

static RUN: Hook<RunScript, ScriptRuns> = Hook::new("Script runner");

static TICK: Tick = Tick::new();

thread_local! {
    static DEPTH: Cell<u8> = const { Cell::new(0) };
}

static LOG: SharedLog<Log> = SharedLog::new();

pub unsafe fn close() {
    LOG.close();
}

fn log(run: &Run) {
    let Some(log) = LOG.get() else { return };
    log.push(LOG.elapsed().as_micros() as u64, run);
    if run.phase == phase::START {
        if let Some(&(arg_kind::INT, id)) = run.args.first() {
            wake(log.subscribers_for(id), script_wake_event_name, |slot| {
                log.unsubscribe(slot)
            });
        }
    }
}

struct Event {
    event_type: i32,
    arg_count: u16,
    args: [(u8, i32); ARG_COUNT],
    kept: usize,
}

impl Event {
    fn args(&self) -> &[(u8, i32)] {
        &self.args[..self.kept]
    }
}

fn read_event(event: u64, rule: &ScriptRuns) -> Option<Event> {
    let memory = OwnMemory;
    let [event_type, count, args] =
        [rule.event_type, rule.arg_count, rule.args].map(|offset| offset as usize);
    let mut block = [0; EVENT_SIZE];
    let block = block.get_mut(..(event_type + 4).max(count + 4).max(args + 8))?;
    if !memory.read(event, block) {
        return None;
    }
    let event_type = i32_at(block, event_type);
    let count = i32_at(block, count);
    let args = u64::from_le_bytes(block[args..args + 8].try_into().unwrap());
    if !(0..=MAX_ARGS).contains(&count) {
        return None;
    }
    let mut variants = [[0; ARG_SIZE as usize]; ARG_COUNT];
    let variants = &mut variants[..ARG_COUNT.min(count as usize)];
    let mut read = [(arg_kind::OTHER, 0); ARG_COUNT];
    let mut kept = 0;
    if args != 0 && count > 0 && memory.read(args, variants.as_flattened_mut()) {
        kept = variants.len();
        for (slot, arg) in read.iter_mut().zip(variants) {
            *slot = match arg[ARG_KIND as usize] {
                KIND_INT => (arg_kind::INT, i32_at(arg, 0)),
                2 => (arg_kind::STRING, 0),
                _ => (arg_kind::OTHER, 0),
            };
        }
    }
    Some(Event {
        event_type,
        arg_count: count as u16,
        args: read,
        kept,
    })
}

fn i32_at(block: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(block[at..at + 4].try_into().unwrap())
}

unsafe extern "system" fn run(
    client: *mut c_void,
    event: *mut c_void,
    max_operations: i32,
    flags: i32,
) {
    let _call = HookCall::enter();
    let (detour, rule) = RUN.get().unwrap();
    let depth = DEPTH.with(|depth| depth.replace(depth.get().saturating_add(1)));
    let read = if event.is_null() {
        None
    } else {
        catch_unwind(AssertUnwindSafe(|| read_event(event as u64, rule)))
            .ok()
            .flatten()
    };
    let log_phase = |phase| {
        if let Some(event) = &read {
            let _ = catch_unwind(AssertUnwindSafe(|| {
                log(&Run {
                    phase,
                    event_type: event.event_type,
                    tick: TICK.read(),
                    depth,
                    arg_count: event.arg_count,
                    args: event.args(),
                })
            }));
        }
    };
    log_phase(phase::START);
    if let Some(&(arg_kind::INT, id)) = read.as_ref().and_then(|event| event.args().first()) {
        let _ = catch_unwind(|| super::plugins::on_script(id));
    }
    detour.call(client, event, max_operations, flags);
    DEPTH.with(|d| d.set(depth));
    log_phase(phase::END);
    if depth == 0 && !event.is_null() {
        let cycle = event.byte_add(EVENT_CYCLE).cast::<i32>().read_unaligned();
        let _ = catch_unwind(AssertUnwindSafe(|| {
            super::plugins::after_scripts(|id| {
                let mut started = Started::new(rule, id, cycle);
                detour.call(client, started.event(), max_operations, flags);
            })
        }));
    }
}

const EVENT_SIZE: usize = 0x100;
const EVENT_CYCLE: usize = 0x88;
const EVENT_TEXT_ROOM: usize = 0x87;
const EMPTY_TEXT_ROOM: u8 = 0x17;
const ORDINARY_SCRIPT: i32 = 76;

struct Started {
    event: [u64; EVENT_SIZE / 8],
    args: [u64; ARG_SIZE as usize / 8],
}

impl Started {
    fn new(rule: &ScriptRuns, id: i32, cycle: i32) -> Box<Self> {
        let mut started = Box::new(Self {
            event: [0; EVENT_SIZE / 8],
            args: [0; ARG_SIZE as usize / 8],
        });
        started.args[0] = id as u32 as u64;
        started.args[ARG_KIND as usize / 8] = KIND_INT as u64;
        let args = started.args.as_ptr() as u64;
        let mut put = |at: usize, bytes: &[u8]| unsafe {
            let event = started.event.as_mut_ptr().cast::<u8>();
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), event.add(at), bytes.len());
        };
        put(rule.arg_count as usize, &1i32.to_le_bytes());
        put(rule.args as usize, &args.to_le_bytes());
        put(EVENT_TEXT_ROOM, &[EMPTY_TEXT_ROOM]);
        put(EVENT_CYCLE, &cycle.to_le_bytes());
        put(rule.event_type as usize, &ORDINARY_SCRIPT.to_le_bytes());
        started
    }

    fn event(&mut self) -> *mut c_void {
        self.event.as_mut_ptr().cast()
    }
}

pub unsafe fn hook(module_base: u64, rule: ScriptRuns, tick: Option<(u32, u32)>) {
    if RUN.get().is_some() || !LOG.open(script_runs_memory_name, "script", |log| log.init()) {
        return;
    }
    TICK.set(module_base, tick);
    RUN.install(module_base + rule.function as u64, run, rule);
}

pub unsafe fn unhook() {
    RUN.disable();
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULE: ScriptRuns = ScriptRuns {
        function: 0,
        event_type: 0x8c,
        arg_count: 8,
        args: 0x10,
    };

    fn with_args(count: i32, args: &[[u64; 5]]) -> Option<Event> {
        let mut started = Started::new(&RULE, 0, 0);
        started.event[1] = count as u32 as u64;
        started.event[2] = args.as_ptr() as u64;
        read_event(started.event() as u64, &RULE)
    }

    #[test]
    fn a_started_script_reads_back() {
        let mut started = Started::new(&RULE, 6697, 5);
        let event = read_event(started.event() as u64, &RULE).unwrap();
        assert_eq!((event.event_type, event.arg_count), (ORDINARY_SCRIPT, 1));
        assert_eq!(event.args(), [(arg_kind::INT, 6697)]);
    }

    #[test]
    fn arguments_keep_their_kinds_and_only_the_first_are_read() {
        let arg = |value: i32, kind: u64| [value as u32 as u64, 0, 0, 0, kind];
        let args: Vec<_> = (0..20).map(|i| arg(-i, (i % 3) as u64)).collect();
        let event = with_args(20, &args).unwrap();
        assert_eq!((event.arg_count, event.kept), (20, ARG_COUNT));
        assert_eq!(
            event.args()[..3],
            [
                (arg_kind::OTHER, 0),
                (arg_kind::INT, -1),
                (arg_kind::STRING, 0)
            ]
        );
    }

    #[test]
    fn a_count_out_of_range_is_refused_and_no_arguments_are_fine() {
        assert!(with_args(-1, &[]).is_none());
        assert!(with_args(MAX_ARGS + 1, &[]).is_none());
        assert!(with_args(0, &[]).unwrap().args().is_empty());
    }
}
