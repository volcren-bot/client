use serde::{Deserialize, Serialize};

use crate::memory::{Memory, Snapshot, byte};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SwapOption {
    pub option: String,
    pub parents: Vec<String>,
    pub below_walk: bool,
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Swap {
    pub target: String,
    pub id: Option<i32>,
    pub path: Vec<String>,
    pub options: Vec<SwapOption>,
}

fn untagged(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(close) = rest.strip_prefix('<').and_then(|tag| tag.find('>')) {
            rest = &rest[close + 2..];
            continue;
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

fn subject_name(target: &str) -> String {
    let name = untagged(target);
    let name = match name.find("(level-") {
        Some(level) => &name[..level],
        None => &name,
    };
    name.trim().to_owned()
}

pub fn glob(pattern: &str, text: &str) -> bool {
    let lower = |s: &str| -> Vec<char> { s.chars().map(|c| c.to_ascii_lowercase()).collect() };
    let (pattern, text) = (lower(pattern), lower(&untagged(text)));
    let (mut p, mut t) = (0, 0);
    let mut star = None;
    while t < text.len() {
        if pattern.get(p) == Some(&'*') {
            p += 1;
            star = Some((p, t));
        } else if pattern.get(p) == Some(&text[t]) {
            p += 1;
            t += 1;
        } else if let Some((after, from)) = star {
            p = after;
            t = from + 1;
            star = Some((after, from + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

pub fn subject_matches(swap: &Swap, target: &str, id: i32) -> bool {
    swap.path.is_empty()
        && match swap.id {
            Some(swap_id) => swap_id == id,
            None => glob(&swap.target, &subject_name(target)),
        }
}

fn keys(swap: &Swap) -> impl Iterator<Item = (&SwapOption, i32)> {
    let shown: Vec<&SwapOption> = swap.options.iter().filter(|o| !o.hidden).collect();
    let above = shown.iter().filter(|o| !o.below_walk).count() as i32;
    shown.into_iter().enumerate().map(move |(i, option)| {
        let i = i as i32;
        (option, if i < above { above - i } else { above - i - 1 })
    })
}

pub fn option_key(
    swaps: &[Swap],
    target: &str,
    id: i32,
    option: &str,
    parents: &[&str],
) -> Option<i32> {
    swaps
        .iter()
        .filter(|swap| subject_matches(swap, target, id))
        .find_map(|swap| {
            keys(swap).find_map(|(rule, key)| {
                (rule.parents.len() == parents.len()
                    && rule.parents.iter().zip(parents).all(|(p, o)| glob(p, o))
                    && glob(&rule.option, option))
                .then_some(key)
            })
        })
}

pub fn hidden(swaps: &[Swap], target: &str, id: i32, option: &str) -> bool {
    swaps.iter().any(|swap| {
        subject_matches(swap, target, id)
            && swap
                .options
                .iter()
                .any(|o| o.hidden && o.parents.is_empty() && glob(&o.option, option))
    })
}

const RULE_SIZE: u64 = 0x40;
const HIDDEN_RULE_SIZE: u64 = 0x38;
const RULE_SEGMENTS: u64 = 0x8;
const RULE_OPTIONS: u64 = 0x20;
const RULE_ABOVE: u64 = 0x38;
const SET_HIDDEN: u64 = 0x18;
const SEGMENT_SIZE: u64 = 0x68;
const OPTION_SIZE: u64 = 0x18;
const LONG_FLAG: u64 = 0x17;
const MAX_RULES: u64 = 4096;
const MAX_ITEMS: u64 = 256;
const MAX_TEXT: u64 = 0x400;

pub(crate) fn vector<M: Memory>(
    memory: &M,
    at: u64,
    size: u64,
    max: u64,
) -> Option<(Snapshot<'_, M>, impl Iterator<Item = u64>)> {
    let (begin, end) = (memory.u64(at)?, memory.u64(at + 8)?);
    if end < begin || (end - begin) % size != 0 || (end - begin) / size > max {
        return None;
    }
    let mut items = Snapshot::new(memory, (end - begin) as usize);
    items.load(begin);
    Some((
        items,
        (0..(end - begin) / size).map(move |k| begin + k * size),
    ))
}

fn text(memory: &impl Memory, at: u64) -> Option<String> {
    let flag = byte(memory, at + LONG_FLAG)?;
    let (data, len) = if flag & 0x80 != 0 {
        (memory.u64(at)?, memory.u64(at + 8)?)
    } else {
        (at, LONG_FLAG.checked_sub(u64::from(flag))?)
    };
    if len > MAX_TEXT {
        return None;
    }
    let mut bytes = vec![0; len as usize];
    (len == 0 || memory.read(data, &mut bytes)).then(|| bytes.iter().map(|&b| b as char).collect())
}

fn segments(memory: &impl Memory, at: u64) -> Option<Vec<String>> {
    let (items, addresses) = vector(memory, at, SEGMENT_SIZE, MAX_ITEMS)?;
    addresses.map(|segment| text(&items, segment)).collect()
}

fn rule(memory: &impl Memory, at: u64, hidden: bool) -> Option<Swap> {
    let id = memory.i32(at)?;
    let mut names = segments(memory, at + RULE_SEGMENTS)?.into_iter();
    let target = names.next().unwrap_or_default();
    let above = if hidden {
        u64::MAX
    } else {
        u64::from(byte(memory, at + RULE_ABOVE)?)
    };
    let (items, addresses) = vector(memory, at + RULE_OPTIONS, OPTION_SIZE, MAX_ITEMS)?;
    let options = addresses
        .enumerate()
        .map(|(i, path)| {
            let mut path = segments(&items, path)?;
            let option = path.pop()?;
            Some(SwapOption {
                option,
                parents: path,
                below_walk: i as u64 >= above,
                hidden,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Swap {
        target,
        id: (id != -1).then_some(id),
        path: names.collect(),
        options,
    })
}

pub fn read_set(memory: &impl Memory, set: u64) -> Option<Vec<Swap>> {
    let (ordered, rules) = vector(memory, set, RULE_SIZE, MAX_RULES)?;
    let (hidden, hidden_rules) = vector(memory, set + SET_HIDDEN, HIDDEN_RULE_SIZE, MAX_RULES)?;
    rules
        .map(|at| rule(&ordered, at, false))
        .chain(hidden_rules.map(|at| rule(&hidden, at, true)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::{Counting, Fake};

    fn swap(target: &str, options: &[&str]) -> Swap {
        Swap {
            target: target.into(),
            options: options
                .iter()
                .map(|o| SwapOption {
                    option: o.trim_start_matches(['-', '!']).into(),
                    below_walk: o.starts_with('-'),
                    hidden: o.starts_with('!'),
                    ..SwapOption::default()
                })
                .collect(),
            ..Swap::default()
        }
    }

    #[test]
    fn glob_matches_like_the_client() {
        assert!(glob("Rune axe", "rune AXE"));
        assert!(!glob("Rune axe", "Rune axes"));
        assert!(glob("Rune*", "Rune scimitar"));
        assert!(glob("*axe", "Dragon axe"));
        assert!(glob("*ru*", "Adamant crush"));
        assert!(glob("D*n *e", "Dragon axe"));
        assert!(!glob("D*n *e", "Dragon axes"));
        assert!(glob("*", ""));
        assert!(!glob("a", ""));
        assert!(glob("Rune axe", "<col=ff9040>Rune axe</col>"));
    }

    #[test]
    fn subject_name_drops_the_level_tags_and_spaces() {
        assert_eq!(subject_name(" Hellhound (level-122) "), "Hellhound");
        assert_eq!(subject_name("Man  (level-2) (Sweep)"), "Man");
        assert_eq!(subject_name("Man (level2)"), "Man (level2)");
        assert_eq!(
            subject_name("<col=ffff00>Book</col> (Volume 1)"),
            "Book (Volume 1)"
        );
        assert_eq!(untagged("a < b"), "a < b");
        assert_eq!(untagged("é<br>ü"), "éü");
    }

    #[test]
    fn option_key_counts_down_and_below_walk_goes_negative() {
        let swaps = [swap(
            "Hellhound",
            &["Examine", "Attack", "-Walk here", "!Use"],
        )];
        let key = |option| option_key(&swaps, "Hellhound (level-122)", 104, option, &[]);
        assert_eq!(
            (key("Examine"), key("Attack"), key("Walk here"), key("Use")),
            (Some(2), Some(1), Some(-1), None)
        );
        assert!(hidden(&swaps, "Hellhound", 104, "use"));
        assert!(!hidden(&swaps, "Hellhound", 104, "Attack"));
    }

    #[test]
    fn option_key_takes_the_first_rule_that_lists_the_option() {
        let swaps = [
            swap("Hell*", &["Examine"]),
            swap("Hellhound", &["Talk", "Attack"]),
        ];
        let key = |option| option_key(&swaps, "Hellhound", 1, option, &[]);
        assert_eq!(
            (key("Examine"), key("Talk"), key("Attack")),
            (Some(1), Some(2), Some(1))
        );
    }

    fn put_text(m: &mut Fake, at: u64, data: u64, value: &str) {
        if value.len() < LONG_FLAG as usize {
            m.put(at, value.as_bytes());
            m.put(at + LONG_FLAG, &[(LONG_FLAG as usize - value.len()) as u8]);
        } else {
            m.put_u64(at, data);
            m.put_u64(at + 8, value.len() as u64);
            m.put(at + LONG_FLAG, &[0x80]);
            m.put(data, value.as_bytes());
        }
    }

    fn put_segments(m: &mut Fake, at: u64, base: u64, values: &[&str]) {
        m.put(base, &vec![0; values.len() * SEGMENT_SIZE as usize]);
        m.put_u64(at, base);
        m.put_u64(at + 8, base + values.len() as u64 * SEGMENT_SIZE);
        for (k, value) in values.iter().enumerate() {
            let segment = base + k as u64 * SEGMENT_SIZE;
            put_text(m, segment, segment + 0x40, value);
        }
    }

    #[test]
    fn read_set_reads_ordered_and_hidden_rules() {
        let mut m = Fake::default();
        let set = 0x1000;
        m.put(0x2000, &[0; RULE_SIZE as usize]);
        m.put(0x3000, &[0; HIDDEN_RULE_SIZE as usize]);
        m.put(0x5000, &[0; 2 * OPTION_SIZE as usize]);
        m.put(0x9000, &[0; OPTION_SIZE as usize]);
        m.put_u64(set, 0x2000);
        m.put_u64(set + 8, 0x2000 + RULE_SIZE);
        m.put_u64(set + SET_HIDDEN, 0x3000);
        m.put_u64(set + SET_HIDDEN + 8, 0x3000 + HIDDEN_RULE_SIZE);
        m.put_i32(0x2000, -1);
        put_segments(
            &mut m,
            0x2000 + RULE_SEGMENTS,
            0x4000,
            &["Book of the Dead"],
        );
        m.put_u64(0x2000 + RULE_OPTIONS, 0x5000);
        m.put_u64(0x2000 + RULE_OPTIONS + 8, 0x5000 + 2 * OPTION_SIZE);
        put_segments(
            &mut m,
            0x5000,
            0x6000,
            &["Reminisce", "History and Hearsay"],
        );
        put_segments(&mut m, 0x5000 + OPTION_SIZE, 0x7000, &["Read"]);
        m.put(0x2000 + RULE_ABOVE, &[1]);
        m.put_i32(0x3000, 9764864);
        put_segments(&mut m, 0x3000 + RULE_SEGMENTS, 0x8000, &["", "Talk"]);
        m.put_u64(0x3000 + RULE_OPTIONS, 0x9000);
        m.put_u64(0x3000 + RULE_OPTIONS + 8, 0x9000 + OPTION_SIZE);
        put_segments(&mut m, 0x9000, 0xa000, &["Use"]);
        let counting = Counting(&m, Default::default());
        let swaps = read_set(&counting, set).unwrap();
        assert_eq!(counting.1.get(), 13);
        assert_eq!(swaps.len(), 2);
        assert_eq!(
            (swaps[0].id, swaps[0].target.as_str()),
            (None, "Book of the Dead")
        );
        assert_eq!(swaps[0].options[0].parents, ["Reminisce"]);
        assert_eq!(swaps[0].options[0].option, "History and Hearsay");
        assert!(!swaps[0].options[0].below_walk && swaps[0].options[1].below_walk);
        assert_eq!(
            (swaps[1].id, swaps[1].path.as_slice()),
            (Some(9764864), &["Talk".to_owned()][..])
        );
        assert!(swaps[1].options[0].hidden);
    }
}
