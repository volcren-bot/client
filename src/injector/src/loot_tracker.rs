use std::{
    collections::{BTreeMap, BTreeSet},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::JoinHandle,
    time::{Duration, Instant},
};

use decode::{plugins::encode, run_loot::Report};

use crate::{
    Item, ItemChange, ItemWatcher,
    config::Value,
    enum_def, every_item_def, game_state,
    item_catalog::Catalog,
    item_containers,
    ledger::{self, Banked, EXCHANGE, INVENTORY, Ledger, Offer, STORES, Seen},
    sub_interfaces, varbit, varps, wait_watchers, widget, widget_children,
    win::PluginsLink,
};

const LOOK_EVERY: Duration = Duration::from_millis(600);
const QUIET: Duration = Duration::from_millis(60);
const SETTLE_AT_MOST: Duration = Duration::from_millis(300);
const STOP_CHECK: Duration = Duration::from_millis(100);
const REPORT_EVERY: Duration = Duration::from_secs(1);
const CHANGES_PER_READ: usize = 4096;
const CHANGES_KEPT: usize = 16384;
const RETRY_AFTER: Duration = Duration::from_secs(5);

const LOGGED_IN: i32 = 30;
const LOGIN_TICKS: i32 = 3;
const EMPTY_INVENTORY_TICKS: i32 = 8;

const RUNES_ENUM: i32 = 982;
const RUNE_POUCH: [(i32, i32); 6] = [
    (29, 1624),
    (1622, 1625),
    (1623, 1626),
    (14285, 14286),
    (15373, 15375),
    (15374, 15376),
];
const BOLTS_ENUM: i32 = 336;
const BOLT_POUCH: [(i32, i32); 4] = [(2473, 2469), (2474, 2470), (2475, 2471), (2476, 2472)];
const QUIVER_AMMO_VARP: usize = 4142;
const QUIVER_AMOUNT_VARP: usize = 4141;
const GRAVE_VARBIT: i32 = 10464;
const COFFER_VARBITS: [i32; 2] = [5357, 74];

const OFFER_SLOTS: std::ops::Range<u16> = 7..15;
const OFFER_TITLE: i32 = 16;
const OFFER_ITEM: i32 = 18;
const OFFER_BAR_BACK: i32 = 21;
const OFFER_BAR: i32 = 22;
const OFFER_PRICE: i32 = 25;

const VIALS_VARP: usize = 4286;
const VIAL: i32 = 229;
const POTION_STORAGE: [(usize, i32); 112] = [
    (4287, 3032),
    (4288, 26340),
    (4289, 12905),
    (4290, 12913),
    (4291, 5943),
    (4292, 5952),
    (4293, 2452),
    (4294, 2446),
    (4295, 2428),
    (4296, 22461),
    (4297, 22449),
    (4298, 9739),
    (4299, 6470),
    (4300, 2432),
    (4301, 24635),
    (4302, 24623),
    (4303, 23745),
    (4304, 23733),
    (4305, 23697),
    (4306, 23685),
    (4307, 23721),
    (4308, 23709),
    (4309, 3008),
    (4310, 11951),
    (4311, 22209),
    (4312, 2438),
    (4313, 27629),
    (4314, 30137),
    (4315, 7660),
    (4316, 9998),
    (4317, 9021),
    (4318, 3040),
    (4319, 27202),
    (4320, 2434),
    (4321, 2444),
    (4322, 4842),
    (4323, 2430),
    (4324, 10925),
    (4325, 6685),
    (4326, 3408),
    (4327, 12625),
    (4328, 113),
    (4329, 21978),
    (4330, 2436),
    (4331, 12695),
    (4332, 2442),
    (4333, 3016),
    (4334, 3024),
    (4335, 2440),
    (4336, 2448),
    (4337, 187),
    (4338, 5937),
    (4339, 5940),
    (4340, 2450),
    (4341, 30125),
    (4342, 11429),
    (4343, 11433),
    (4344, 11437),
    (4345, 11443),
    (4346, 11449),
    (4347, 11453),
    (4348, 11457),
    (4349, 11461),
    (4350, 11445),
    (4351, 11465),
    (4352, 11469),
    (4353, 11473),
    (4354, 11477),
    (4355, 11481),
    (4356, 11517),
    (4357, 11485),
    (4358, 11489),
    (4359, 11493),
    (4360, 11497),
    (4361, 11501),
    (4362, 11505),
    (4363, 11509),
    (4364, 11513),
    (4365, 11521),
    (4366, 12633),
    (4367, 11960),
    (4368, 26350),
    (4369, 21994),
    (4370, 22221),
    (4371, 91),
    (4372, 93),
    (4373, 95),
    (4374, 97),
    (4375, 99),
    (4376, 3002),
    (4377, 101),
    (4378, 103),
    (4379, 105),
    (4380, 3004),
    (4381, 107),
    (4382, 2483),
    (4383, 109),
    (4384, 111),
    (4481, 24598),
    (4482, 29824),
    (4483, 22443),
    (4497, 30100),
    (4700, 30875),
    (4929, 31650),
    (4930, 31638),
    (4931, 31614),
    (4932, 31602),
    (4933, 31626),
    (4934, 31662),
    (4935, 31665),
    (4936, 31668),
    (4937, 31587),
];

pub struct LootTracker {
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl LootTracker {
    pub fn start(pid: u32, print: impl Fn(String) + Send + 'static) -> Self {
        let (stop, stopped) = mpsc::channel();
        let banked = ledger::listen_for_banked();
        let thread = std::thread::Builder::new()
            .name("loot".into())
            .spawn(move || track(pid, &stopped, &banked, print))
            .ok();
        Self {
            stop: Some(stop),
            thread,
        }
    }
}

impl Drop for LootTracker {
    fn drop(&mut self) {
        ledger::stop_banked();
        self.stop.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn stops_within(stopped: &Receiver<()>, time: Duration) -> bool {
    stopped.recv_timeout(time) != Err(RecvTimeoutError::Timeout)
}

fn track(pid: u32, stopped: &Receiver<()>, banked: &Receiver<Banked>, print: impl Fn(String)) {
    let mut tracker = loop {
        match Tracker::new(pid) {
            Ok(tracker) => break tracker,
            Err(_) if stops_within(stopped, RETRY_AFTER) => return,
            Err(_) => {}
        }
    };
    loop {
        let stopping = stops_within(stopped, Duration::ZERO);
        for banked in banked.try_iter() {
            tracker.ledger.bank(banked);
        }
        tracker.step(stopping, &print);
        if stopping {
            return;
        }
    }
}

struct Pouch {
    slots: &'static [(i32, i32)],
    items: BTreeMap<i32, i32>,
}

impl Pouch {
    fn new(pid: u32, id: i32, slots: &'static [(i32, i32)]) -> Result<Self, String> {
        let def = enum_def(pid, id)?.ok_or_else(|| format!("no enum {id}"))?;
        let items = def
            .entries
            .into_iter()
            .filter_map(|entry| match entry.value {
                Value::Int(item) => Some((entry.key, i32::try_from(item).ok()?)),
                Value::Str(_) => None,
            })
            .collect();
        Ok(Self { slots, items })
    }

    fn read(&self, pid: u32) -> Option<Vec<(i32, i64)>> {
        let mut held = Vec::new();
        for &(kind, amount) in self.slots {
            let kind = varbit(pid, kind).ok()??;
            let amount = varbit(pid, amount).ok()??;
            if let Some(&item) = self.items.get(&kind)
                && amount > 0
            {
                held.push((item, i64::from(amount)));
            }
        }
        Some(held)
    }
}

fn containers(pid: u32) -> Option<BTreeMap<i32, Vec<Item>>> {
    Some(item_containers(pid).ok()?.into_iter().collect())
}

fn whole_number(text: &str) -> Option<i64> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

fn offers(pid: u32) -> Option<Vec<Offer>> {
    let mut found = Vec::new();
    for slot in OFFER_SLOTS {
        if widget(pid, EXCHANGE as u16, slot).ok()??.hidden {
            return None;
        }
        let parts = widget_children(pid, EXCHANGE as u16, slot).ok()??;
        let part = |index: i32| parts.iter().find(|part| part.index == index);
        let title = part(OFFER_TITLE)?.text.as_deref()?;
        if title == "Empty" {
            continue;
        }
        let item = part(OFFER_ITEM)?;
        let whole = part(OFFER_BAR_BACK)?.width.max(1);
        found.push(Offer {
            buying: title == "Buy",
            id: item.item_id,
            quantity: i64::from(item.item_quantity),
            price: whole_number(part(OFFER_PRICE)?.text.as_deref()?)?,
            left: 1.0 - f64::from(part(OFFER_BAR)?.width.clamp(0, whole)) / f64::from(whole),
        });
    }
    Some(found)
}

struct Client {
    pid: u32,
    pouches: [Pouch; 2],
    watcher: Option<ItemWatcher>,
    changes: Vec<ItemChange>,
    stores: BTreeSet<i32>,
}

impl Client {
    fn new(pid: u32) -> Result<Self, String> {
        Ok(Self {
            pid,
            watcher: ItemWatcher::new(pid).ok(),
            pouches: [
                Pouch::new(pid, RUNES_ENUM, &RUNE_POUCH)?,
                Pouch::new(pid, BOLTS_ENUM, &BOLT_POUCH)?,
            ],
            changes: Vec::new(),
            stores: BTreeSet::new(),
        })
    }

    fn changes_within(&self, time: Duration) -> bool {
        wait_watchers(self.watcher.as_ref(), None, None, time)
    }

    fn settle(&mut self) {
        let start = Instant::now();
        loop {
            if let Some(watcher) = &mut self.watcher {
                self.changes.extend(watcher.read(CHANGES_PER_READ).changes);
            }
            if start.elapsed() > SETTLE_AT_MOST || !self.changes_within(QUIET) {
                break;
            }
        }
        let extra = self.changes.len().saturating_sub(CHANGES_KEPT);
        self.changes.drain(..extra);
    }

    fn read(&mut self) -> Option<Seen> {
        let pid = self.pid;
        let state = game_state(pid).ok()?;
        let tick = state.tick_count?;
        if state.game_state != Some(LOGGED_IN) || tick < LOGIN_TICKS {
            return None;
        }
        let held = containers(pid)?;
        if !held.contains_key(&INVENTORY) && tick < EMPTY_INVENTORY_TICKS {
            return None;
        }
        let opened: Vec<i32> = STORES
            .iter()
            .map(|&(id, _)| id)
            .filter(|id| held.contains_key(id) && !self.stores.contains(id))
            .collect();
        if !opened.is_empty() && containers(pid)? != held {
            return None;
        }
        let varps = varps(pid).ok()??;
        let varp = |id: usize| varps.get(id).copied().unwrap_or(0);
        let mut pouches = Vec::new();
        for pouch in &self.pouches {
            pouches.extend(pouch.read(pid)?);
        }
        pouches.push((varp(QUIVER_AMMO_VARP), i64::from(varp(QUIVER_AMOUNT_VARP))));
        pouches.push((VIAL, i64::from(varp(VIALS_VARP))));
        let open: BTreeSet<i32> = sub_interfaces(pid)
            .ok()??
            .iter()
            .map(|interface| interface.group)
            .collect();
        let offers = open.contains(&EXCHANGE).then(|| offers(pid)).flatten();
        let seen = Seen {
            tick,
            account: state.account_name,
            containers: held,
            changes: std::mem::take(&mut self.changes),
            pouches,
            stored_doses: POTION_STORAGE
                .iter()
                .map(|&(id, item)| (item, i64::from(varp(id))))
                .collect(),
            open,
            grave: varbit(pid, GRAVE_VARBIT).ok()?? > 0,
            coffers: COFFER_VARBITS
                .iter()
                .map(|&id| varbit(pid, id).ok()?.map(i64::from))
                .collect::<Option<_>>()?,
            offers,
        };
        self.stores.extend(opened);
        Some(seen)
    }
}

#[derive(Default)]
struct Reported(Option<(Instant, Report)>);

impl Reported {
    fn is_due(&self, report: &Report, stopping: bool) -> bool {
        self.0
            .as_ref()
            .is_none_or(|(at, last)| last != report && (stopping || at.elapsed() >= REPORT_EVERY))
    }

    fn sent(&mut self, report: &Report) {
        self.0 = Some((Instant::now(), report.clone()));
    }
}

struct Tracker {
    client: Client,
    agent: PluginsLink,
    ledger: Ledger,
    looked_at: Option<Instant>,
    printed: Reported,
    published: Reported,
}

impl Tracker {
    fn new(pid: u32) -> Result<Self, String> {
        let mut client = Client::new(pid)?;
        let first = client.read();
        let mut ledger = Ledger::new(Catalog::new(&every_item_def(pid)?));
        if let Some(first) = &first {
            ledger.observe(first);
        }
        Ok(Self {
            client,
            agent: PluginsLink::open(pid)?,
            ledger,
            looked_at: None,
            printed: Reported::default(),
            published: Reported::default(),
        })
    }

    fn step(&mut self, stopping: bool, print: impl Fn(String)) {
        let changed = stopping || self.client.changes_within(STOP_CHECK);
        let due = self.looked_at.is_none_or(|at| at.elapsed() >= LOOK_EVERY);
        if changed || due {
            self.client.settle();
            self.looked_at = Some(Instant::now());
            if let Some(seen) = self.client.read() {
                self.ledger.observe(&seen);
            }
        }
        let Some(report) = self.ledger.report() else {
            return;
        };
        if self.printed.is_due(&report, stopping) {
            print(ledger::line(&report));
            self.printed.sent(&report);
        }
        if self.published.is_due(&report, stopping) {
            let sent = self
                .agent
                .shared()
                .run_loot()
                .publish(std::process::id(), &encode(&report));
            if sent.is_ok() {
                self.published.sent(&report);
            }
        }
    }
}
