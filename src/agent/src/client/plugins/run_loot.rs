use std::sync::{Mutex, PoisonError};

use decode::run_loot::{Entry, Report};

use super::{
    external,
    runs::{Gains, Run, Tracked},
};

const COINS: i32 = 995;
const PLATINUM: i32 = 13204;
const PLATINUM_VALUE: i32 = 1000;

static STATE: Mutex<Tracked<Report>> = Mutex::new(Tracked::new());
static CLOSED: Mutex<[bool; 2]> = Mutex::new([false; 2]);

impl Gains for Report {
    fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: i32,
    pub name: String,
    pub count: i64,
    pub unit: &'static str,
    pub each: Option<f64>,
}

impl Row {
    fn new(entry: &Entry, price: impl Fn(i32) -> Option<i32>) -> Self {
        let price = |id| match id {
            COINS => Some(1.0),
            PLATINUM => Some(f64::from(PLATINUM_VALUE)),
            _ => price(id).filter(|&price| price > 0).map(f64::from),
        };
        let whole = price(entry.id);
        let (unit, each) = match &entry.doses {
            Some(doses) => {
                let empty = doses.empty.and_then(price).unwrap_or(0.0);
                let each = |whole: f64| (whole - empty).max(0.0) / doses.per_item.max(1) as f64;
                let unit = if doses.drinkable { " doses" } else { " uses" };
                (unit, whole.map(each))
            }
            None => ("", whole),
        };
        Self {
            id: entry.id,
            name: entry.name.clone(),
            count: entry.quantity.abs(),
            unit,
            each,
        }
    }

    pub fn worth(&self) -> Option<i64> {
        Some((self.each? * self.count as f64).round() as i64)
    }
}

pub fn sides(report: &Report, price: impl Fn(i32) -> Option<i32>) -> [Vec<Row>; 2] {
    [true, false].map(|earned| {
        let entries = report.items.iter();
        let mut rows: Vec<Row> = entries
            .filter(|entry| (entry.quantity > 0) == earned)
            .map(|entry| Row::new(entry, &price))
            .collect();
        rows.sort_by(|a, b| {
            let worth = b.worth().cmp(&a.worth());
            worth.then_with(|| a.name.cmp(&b.name))
        });
        rows
    })
}

pub fn item_ids(report: &Report) -> impl Iterator<Item = i32> + '_ {
    report.items.iter().flat_map(|entry| {
        let empty = entry.doses.as_ref().and_then(|doses| doses.empty);
        std::iter::once(entry.id).chain(empty)
    })
}

fn state<T>(with: impl FnOnce(&mut Tracked<Report>) -> T) -> T {
    with(&mut STATE.lock().unwrap_or_else(PoisonError::into_inner))
}

pub fn start(now: u64) {
    state(|state| state.start(now));
}

pub fn follow() {
    let Some(report) = external::run_loot() else {
        return;
    };
    state(|state| {
        if let Some(live) = state.live() {
            *live = report;
        }
    });
}

pub fn end(now: u64) {
    follow();
    state(|state| state.end(now));
}

pub fn shown() -> Option<Run<Report>> {
    state(|state| state.shown())
}

pub fn closed() -> [bool; 2] {
    *CLOSED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn flip_closed(side: usize) {
    let mut closed = CLOSED.lock().unwrap_or_else(PoisonError::into_inner);
    closed[side] = !closed[side];
}

pub fn dismiss() {
    state(Tracked::dismiss);
}

#[cfg(test)]
mod tests {
    use super::*;
    use decode::run_loot::Doses;

    fn entry(id: i32, quantity: i64) -> Entry {
        Entry {
            id,
            name: format!("item {id}"),
            quantity,
            doses: None,
        }
    }

    fn dosed(id: i32, quantity: i64, per_item: i64, empty: Option<i32>) -> Entry {
        Entry {
            doses: Some(Doses {
                per_item,
                drinkable: empty.is_none(),
                empty,
            }),
            ..entry(id, quantity)
        }
    }

    fn price(id: i32) -> Option<i32> {
        match id {
            1 => Some(10_000),
            2 => Some(18_000),
            3 => Some(12_000),
            4 => Some(800),
            _ => Some(0),
        }
    }

    #[test]
    fn splits_sorts_and_values_both_sides() {
        let report = Report {
            items: vec![
                entry(4, -10),
                entry(COINS, 5000),
                entry(PLATINUM, 20),
                entry(99, 1),
                dosed(1, -6, 4, None),
                dosed(2, -1, 6, Some(3)),
            ],
            ..Report::default()
        };
        let shown = sides(&report, price).map(|rows| {
            let rows = rows.iter();
            rows.map(|row| (row.id, row.worth())).collect::<Vec<_>>()
        });
        assert_eq!(
            shown[0],
            [(PLATINUM, Some(20_000)), (COINS, Some(5000)), (99, None)]
        );
        assert_eq!(
            shown[1],
            [(1, Some(15_000)), (4, Some(8000)), (2, Some(1000))]
        );
    }
}
