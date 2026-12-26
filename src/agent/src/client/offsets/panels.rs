use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Panels {
    pub open: u32,
    pub close: u32,
    pub sent_clicks: u32,
}

const HEAD: usize = 24;
const APART: usize = 8;
const TEST_SPAN: usize = 6;
const SENDER_MAX: u32 = 0x1000;

fn uses_table(instrs: &[Instruction], table: u32) -> bool {
    instrs.iter().any(|i| match i.mnemonic() {
        Mnemonic::Add => i.op0_register() == Register::RCX && immediate(i) == Some(table as u64),
        Mnemonic::Lea => {
            i.op0_register() == Register::RCX && i.memory_displacement64() == table as u64
        }
        _ => false,
    })
}

fn tested_clicks(near: &[Instruction]) -> Option<u32> {
    let function = call_target(near.first()?)?;
    let shift = near
        .iter()
        .position(|i| i.mnemonic() == Mnemonic::Sar && i.op0_register() == Register::EAX)?;
    let counts_from_one = near[..shift].iter().any(|i| {
        i.mnemonic() == Mnemonic::Lea
            && i.op0_register() == Register::ECX
            && i.memory_displacement64() as i32 == -1
    });
    let test = near.get(shift + 1)?;
    let tests_bit = test.mnemonic() == Mnemonic::Test
        && test.op0_register() == Register::AL
        && immediate(test) == Some(1);
    (near[shift].op1_register() == Register::CL && counts_from_one && tests_bit).then_some(function)
}

fn find_sent_clicks(pe: &Pe) -> Result<u32, ScanError> {
    let mut found = Vec::new();
    for &(begin, end) in &pe.functions {
        if end - begin <= SENDER_MAX {
            found.extend(
                function_instrs(pe, begin, end)
                    .windows(TEST_SPAN)
                    .filter_map(tested_clicks),
            );
        }
    }
    one(found)
}

pub fn find_panels(pe: &Pe, sub_interfaces: u32, receive: u32) -> Result<Panels, ScanError> {
    let sent_clicks = find_sent_clicks(pe)?;
    let mut known: HashMap<u32, bool> = HashMap::new();
    let mut pairs = Vec::new();
    for (begin, end) in caller_functions(pe, receive) {
        let calls: Vec<(usize, u32)> = function_instrs(pe, begin, end)
            .iter()
            .enumerate()
            .filter_map(|(at, i)| Some((at, call_target(i)?)))
            .collect();
        for near in calls.windows(2) {
            let [(first, close), (second, open)] = [near[0], near[1]];
            let mut takes_table = |function: u32| {
                *known
                    .entry(function)
                    .or_insert_with(|| uses_table(&decode_at(pe, function, HEAD), sub_interfaces))
            };
            if second - first <= APART && close != open && takes_table(close) && takes_table(open) {
                pairs.push(Panels {
                    open,
                    close,
                    sent_clicks,
                });
            }
        }
    }
    one(pairs)
}
