use std::{
    cmp::Reverse,
    sync::Arc,
    time::{Duration, Instant},
};

use decode::run_loot::{Entry, Report};

use crate::loot::Prices;

const COINS: i32 = 995;
const PLATINUM: i32 = 13204;
const PLATINUM_VALUE: f64 = 1000.0;
const STACK_LOOKS: [i32; 10] = [1, 2, 3, 4, 5, 25, 100, 250, 1000, 10000];
const REFRESH_AFTER: Duration = Duration::from_secs(60 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: i32,
    pub name: String,
    pub quantity: String,
    pub look: i32,
    pub each: Option<f64>,
    pub worth: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Section {
    pub rows: Vec<Row>,
    pub worth: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Earnings {
    pub earned: Section,
    pub spent: Section,
}

impl Earnings {
    pub fn net(&self) -> i64 {
        self.earned.worth - self.spent.worth
    }
}

fn price(prices: Option<&Prices>, id: i32) -> Option<f64> {
    match id {
        COINS => Some(1.0),
        PLATINUM => Some(PLATINUM_VALUE),
        _ => prices?.of_item(id).map(|price| price as f64),
    }
}

fn each(prices: Option<&Prices>, entry: &Entry) -> Option<f64> {
    let whole = price(prices, entry.id)?;
    let Some(doses) = &entry.doses else {
        return Some(whole);
    };
    let empty = doses.empty.and_then(|id| price(prices, id)).unwrap_or(0.0);
    Some((whole - empty).max(0.0) / doses.per_item.max(1) as f64)
}

fn quantity(entry: &Entry) -> String {
    let count = entry.quantity.abs();
    let shown = crate::xp::thousands(count);
    let Some(doses) = &entry.doses else {
        return shown;
    };
    let unit = if doses.drinkable { "dose" } else { "use" };
    let plural = if count == 1 { "" } else { "s" };
    format!("{shown} {unit}{plural}")
}

fn look(entry: &Entry) -> i32 {
    let count = entry.quantity.abs();
    STACK_LOOKS
        .into_iter()
        .rev()
        .find(|&look| i64::from(look) <= count)
        .unwrap_or(1)
}

fn section<'a>(entries: impl Iterator<Item = &'a Entry>, prices: Option<&Prices>) -> Section {
    let mut rows: Vec<Row> = entries
        .map(|entry| {
            let each = each(prices, entry);
            Row {
                id: entry.id,
                name: entry.name.clone(),
                quantity: quantity(entry),
                look: look(entry),
                each,
                worth: each.map(|each| (each * entry.quantity.abs() as f64).round() as i64),
            }
        })
        .collect();
    rows.sort_by(|a, b| (Reverse(a.worth), &a.name).cmp(&(Reverse(b.worth), &b.name)));
    let worth = rows.iter().filter_map(|row| row.worth).sum();
    Section { rows, worth }
}

pub fn earnings(report: &Report, prices: Option<&Prices>) -> Earnings {
    let side = |earned: bool| {
        section(
            report
                .items
                .iter()
                .filter(move |entry| (entry.quantity > 0) == earned),
            prices,
        )
    };
    Earnings {
        earned: side(true),
        spent: side(false),
    }
}

pub fn per_hour(worth: i64, time: Duration) -> Option<i64> {
    let hours = time.as_secs_f64() / 3600.0;
    (hours > 0.0).then(|| (worth as f64 / hours).round() as i64)
}

#[derive(Default)]
pub struct PriceFeed {
    pub prices: Option<Arc<Prices>>,
    pub error: Option<String>,
    wanted: bool,
    loading: bool,
    next: Option<Instant>,
}

impl PriceFeed {
    pub fn want(&mut self, now: Instant) -> bool {
        self.wanted = true;
        self.is_due(now)
    }

    fn is_due(&self, now: Instant) -> bool {
        self.wanted && !self.loading && self.next.is_none_or(|next| now >= next)
    }

    pub fn start(&mut self, now: Instant) -> bool {
        let due = self.is_due(now);
        self.loading |= due;
        self.wanted = false;
        due
    }

    pub fn finish(&mut self, now: Instant, result: Result<Arc<Prices>, String>) {
        self.loading = false;
        match result {
            Ok(prices) => {
                self.prices = Some(prices);
                self.error = None;
                self.next = Some(now + REFRESH_AFTER);
            }
            Err(error) => {
                self.error = Some(error);
                self.next = Some(now + RETRY_AFTER);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use decode::run_loot::Doses;

    fn prices() -> Prices {
        Prices::of(&[
            ("Prayer potion(4)", Some(10_000)),
            ("Amulet of glory(6)", Some(18_000)),
            ("Amulet of glory", Some(12_000)),
            ("Shark", Some(800)),
        ])
    }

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

    fn report(items: Vec<Entry>) -> Report {
        Report {
            items,
            ..Default::default()
        }
    }

    #[test]
    fn splits_sorts_and_values_both_sides() {
        let report = report(vec![
            entry(4, -10),
            entry(COINS, 5_000),
            entry(PLATINUM, 20),
            entry(99, 1),
            dosed(1, -6, 4, None),
        ]);
        let earnings = earnings(&report, Some(&prices()));
        let shown = |section: &Section| -> Vec<(i32, Option<i64>)> {
            section.rows.iter().map(|row| (row.id, row.worth)).collect()
        };
        assert_eq!(
            shown(&earnings.earned),
            [(PLATINUM, Some(20_000)), (COINS, Some(5_000)), (99, None)]
        );
        assert_eq!(
            shown(&earnings.spent),
            [(1, Some(15_000)), (4, Some(8_000))]
        );
        assert_eq!(
            (earnings.earned.worth, earnings.spent.worth, earnings.net()),
            (25_000, 23_000, 2_000)
        );
        assert_eq!(earnings.spent.rows[0].quantity, "6 doses");
    }

    #[test]
    fn a_charge_is_worth_what_it_adds_to_the_empty_item() {
        let report = report(vec![dosed(2, -1, 6, Some(3))]);
        let row = &earnings(&report, Some(&prices())).spent.rows[0];
        assert_eq!((row.worth, row.quantity.as_str()), (Some(1_000), "1 use"));
    }

    #[test]
    fn without_prices_only_coins_have_a_value() {
        let report = report(vec![entry(4, 1), entry(COINS, -7)]);
        let earnings = earnings(&report, None);
        assert_eq!(earnings.earned.rows[0].worth, None);
        assert_eq!(earnings.net(), -7);
    }

    #[test]
    fn a_growing_stack_changes_its_look_only_at_the_game_s_steps() {
        let stack = |quantity| look(&entry(COINS, quantity));
        assert_eq!(
            [1, 24, -99, 10_001].map(stack),
            [1, 5, 25, 10_000],
            "so counting coins doesn't draw an icon per amount"
        );
    }

    #[test]
    fn prices_are_fetched_only_when_wanted_and_retried_later() {
        let (mut feed, now) = (PriceFeed::default(), Instant::now());
        assert!(!feed.start(now));
        assert!(feed.want(now));
        assert!(feed.start(now));
        assert!(!feed.want(now), "one fetch at a time");
        feed.finish(now, Err("offline".into()));
        assert!(!feed.want(now));
        assert!(feed.want(now + RETRY_AFTER));
        assert!(feed.start(now + RETRY_AFTER));
        feed.finish(now + RETRY_AFTER, Ok(Arc::new(prices())));
        assert!(feed.error.is_none() && feed.prices.is_some());
        assert!(!feed.want(now + RETRY_AFTER * 2));
    }

    #[test]
    fn rates_need_some_time() {
        assert_eq!(per_hour(1000, Duration::ZERO), None);
        assert_eq!(per_hour(-1000, Duration::from_secs(1800)), Some(-2000));
    }
}
