use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::{
        Mutex,
        mpsc::{self, Receiver, Sender},
    },
};

use decode::run_loot::{Doses, Entry, Held, Report};

use crate::{
    Item, ItemChange,
    item_catalog::{Bag, Catalog, Unit},
};

pub const PREFIX: &str = "\u{1e}LOOT ";

pub const INVENTORY: i32 = 93;
pub const WORN: i32 = 94;
pub const BANK: i32 = 95;
pub const GRAVE: i32 = 525;
const LOOTING_BAG: i32 = 516;
const LOOTING_BAG_ITEMS: [i32; 2] = [11941, 22586];
const COINS: i32 = 995;

pub const STORES: [(i32, &str); 14] = [
    (BANK, "bank"),
    (LOOTING_BAG, "looting bag"),
    (573, "seed box"),
    (583, "raid storage"),
    (626, "seed vault"),
    (651, "tackle box"),
    (855, "huntsman's kit"),
    (963, "cargo hold"),
    (964, "cargo hold"),
    (965, "cargo hold"),
    (966, "cargo hold"),
    (967, "cargo hold"),
    (1012, "knapsack"),
    (1036, "bonesack"),
];

const LOOTING_BAG_WINDOW: i32 = 81;
pub const DEPOSIT_BOX: i32 = 192;
pub const EXCHANGE: i32 = 465;
pub const COLLECTION_BOX: i32 = 402;

const DEATH_TICKS: i32 = 10;
const OFFER_TICKS: i32 = 3;

#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub buying: bool,
    pub id: i32,
    pub quantity: i64,
    pub price: i64,
    pub left: f64,
}

#[derive(Debug, Clone, Default)]
pub struct Seen {
    pub tick: i32,
    pub account: Option<String>,
    pub containers: BTreeMap<i32, Vec<Item>>,
    pub changes: Vec<ItemChange>,
    pub pouches: Vec<(i32, i64)>,
    pub stored_doses: Vec<(i32, i64)>,
    pub open: BTreeSet<i32>,
    pub grave: bool,
    pub coffers: Vec<i64>,
    pub offers: Option<Vec<Offer>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Banked {
    pub id: i32,
    pub quantity: i64,
}

static BANKED: Mutex<Option<Sender<Banked>>> = Mutex::new(None);

pub fn listen_for_banked() -> Receiver<Banked> {
    let (sender, receiver) = mpsc::channel();
    if let Ok(mut banked) = BANKED.lock() {
        *banked = Some(sender);
    }
    receiver
}

pub fn stop_banked() {
    if let Ok(mut banked) = BANKED.lock() {
        banked.take();
    }
}

pub fn report_banked(banked: Banked) {
    if let Ok(listener) = BANKED.lock()
        && let Some(sender) = listener.as_ref()
    {
        let _ = sender.send(banked);
    }
}

pub fn line(report: &Report) -> String {
    format!(
        "{PREFIX}{}",
        serde_json::to_string(report).unwrap_or_default()
    )
}

pub fn parse(payload: &str) -> Option<Report> {
    serde_json::from_str(payload).ok()
}

#[derive(Default)]
struct Grave {
    items: Bag,
    since: Option<i32>,
    older_than_run: bool,
}

#[derive(Default)]
struct Exchange {
    items: Bag,
    offers_at_start: Option<Bag>,
    moved_at: Option<i32>,
}

#[derive(Default)]
struct State {
    account: Option<String>,
    start: Bag,
    carried: Bag,
    stores: BTreeMap<i32, Bag>,
    deposited: Bag,
    grave: Option<Grave>,
    lost: VecDeque<(i32, Bag)>,
    exchange: Exchange,
    coffers: Vec<i64>,
    open: BTreeSet<i32>,
    unchecked_bag: bool,
}

pub struct Ledger {
    catalog: Catalog,
    state: Option<State>,
    early: Vec<Banked>,
}

fn pairs(items: &[Item]) -> impl Iterator<Item = (i32, i64)> {
    items.iter().map(|item| (item.id, i64::from(item.quantity)))
}

fn as_opened(items: &[Item], changes: &[ItemChange], container: i32) -> Vec<Item> {
    let mut slots: BTreeMap<i32, Item> = items.iter().map(|&item| (item.slot, item)).collect();
    let Some(opened) = changes
        .iter()
        .rposition(|change| change.container == container && !change.old_known)
    else {
        return items.to_vec();
    };
    let tick = changes[opened].tick;
    for change in changes[opened..]
        .iter()
        .rev()
        .filter(|change| change.container == container && change.tick != tick)
    {
        slots.insert(
            change.slot,
            Item {
                slot: change.slot,
                id: change.old_item,
                quantity: change.old_quantity,
            },
        );
    }
    slots.into_values().collect()
}

fn within(tick: i32, since: i32, ticks: i32) -> bool {
    (0..=ticks).contains(&(tick - since))
}

impl State {
    fn new(seen: &Seen, carried: Bag) -> Self {
        let mut start = carried.clone();
        start.add(Unit::Item(COINS), seen.coffers.iter().sum());
        Self {
            account: seen.account.clone(),
            start,
            carried,
            grave: seen.grave.then(|| Grave {
                older_than_run: true,
                ..Grave::default()
            }),
            coffers: seen.coffers.clone(),
            ..Self::default()
        }
    }

    fn owned(&self) -> Bag {
        self.stores
            .values()
            .fold(self.carried.clone(), |bag, store| bag.plus(store))
    }

    fn was_open(&self, seen: &Seen, groups: &[i32]) -> bool {
        groups
            .iter()
            .any(|group| seen.open.contains(group) || self.open.contains(group))
    }

    fn open_stores(&mut self, catalog: &Catalog, seen: &Seen, before: &mut Bag) {
        for (id, _) in STORES {
            let Some(items) = seen.containers.get(&id) else {
                continue;
            };
            let deposited = if id == BANK {
                std::mem::take(&mut self.deposited)
            } else {
                Bag::default()
            };
            if self.stores.contains_key(&id) {
                before.extend(&deposited);
            } else {
                let opened = catalog.bag(pairs(&as_opened(items, &seen.changes, id)));
                before.extend(&opened);
                self.start.extend(&opened.minus(&deposited));
            }
            self.stores.insert(id, catalog.bag(pairs(items)));
        }
        let still_open = [&self.open, &seen.open]
            .iter()
            .all(|open| open.contains(&LOOTING_BAG_WINDOW));
        if still_open && !seen.containers.contains_key(&LOOTING_BAG) {
            self.stores.insert(LOOTING_BAG, Bag::default());
        }
    }

    fn empty_into_bank(&mut self, seen: &Seen, gained: &mut Bag) {
        if !seen.containers.contains_key(&BANK) {
            return;
        }
        for (id, store) in &mut self.stores {
            if !seen.containers.contains_key(id) {
                let moved = store.at_most(gained);
                store.take(&moved);
                gained.take(&moved);
            }
        }
    }

    fn fill_coffers(&mut self, seen: &Seen, out: &mut Bag) {
        let coins = Unit::Item(COINS);
        for (before, &now) in self.coffers.iter_mut().zip(&seen.coffers) {
            let added = now - *before;
            if added > 0 {
                let paid = added.min(out.get(coins));
                out.add(coins, -paid);
                self.start.add(coins, added - paid);
            }
            *before = now;
        }
    }

    fn trade(&mut self, catalog: &Catalog, seen: &Seen, out: &mut Bag, gained: &Bag) {
        let trading = self.was_open(seen, &[EXCHANGE, COLLECTION_BOX]);
        let exchange = &mut self.exchange;
        if trading && !out.is_empty() {
            exchange.items.extend(&std::mem::take(out));
            exchange.moved_at = Some(seen.tick);
        }
        exchange.items.take(gained);
        let Some(offers) = &seen.offers else {
            return;
        };
        let mut holding = Bag::default();
        for offer in offers {
            let left = (offer.quantity as f64 * offer.left).ceil() as i64;
            if offer.buying {
                holding.add(Unit::Item(COINS), left * offer.price);
            } else {
                catalog.add(&mut holding, offer.id, left);
            }
        }
        let started = exchange
            .offers_at_start
            .get_or_insert_with(|| holding.clone());
        let settling = exchange
            .moved_at
            .is_some_and(|at| within(seen.tick, at, OFFER_TICKS));
        if !settling {
            let ours = holding.minus(started).gains();
            exchange.items = exchange.items.at_most(&ours);
        }
    }

    fn die(&mut self, catalog: &Catalog, seen: &Seen, out: Bag, gained: &Bag) {
        if !seen.grave {
            if self.grave.take().is_some_and(|grave| grave.older_than_run) {
                self.start.extend(gained);
            }
            self.lost
                .retain(|&(tick, _)| within(seen.tick, tick, DEATH_TICKS));
            if !out.is_empty() {
                self.lost.push_back((seen.tick, out));
            }
            return;
        }
        let lost = &mut self.lost;
        let grave = self.grave.get_or_insert_with(|| Grave {
            items: lost
                .drain(..)
                .filter(|&(tick, _)| within(seen.tick, tick, DEATH_TICKS))
                .fold(Bag::default(), |bag, (_, lost)| bag.plus(&lost)),
            since: Some(seen.tick),
            older_than_run: false,
        });
        if grave
            .since
            .is_some_and(|since| within(seen.tick, since, DEATH_TICKS))
        {
            grave.items.extend(&out);
        }
        match seen.containers.get(&GRAVE) {
            Some(items) => {
                grave.items = catalog.bag(pairs(items));
                if std::mem::take(&mut grave.older_than_run) {
                    let opened = as_opened(items, &seen.changes, GRAVE);
                    self.start.extend(&catalog.bag(pairs(&opened)));
                }
            }
            None => grave.items.take(gained),
        }
    }

    fn observe(&mut self, catalog: &Catalog, seen: &Seen, carried: Bag) {
        let mut before = self.owned();
        self.open_stores(catalog, seen, &mut before);
        self.carried = carried;
        let flow = self.owned().minus(&before);
        let (mut out, mut gained) = (flow.losses(), flow.gains());
        self.empty_into_bank(seen, &mut gained);
        self.fill_coffers(seen, &mut out);
        if self.was_open(seen, &[DEPOSIT_BOX]) && !seen.containers.contains_key(&BANK) {
            self.deposited.extend(&std::mem::take(&mut out));
        }
        self.trade(catalog, seen, &mut out, &gained);
        self.die(catalog, seen, out, &gained);
        self.open.clone_from(&seen.open);
        self.unchecked_bag = !self.stores.contains_key(&LOOTING_BAG)
            && seen
                .containers
                .get(&INVENTORY)
                .is_some_and(|items| items.iter().any(|i| LOOTING_BAG_ITEMS.contains(&i.id)));
    }

    fn bank(&mut self, catalog: &Catalog, banked: Banked) {
        catalog.add(&mut self.deposited, banked.id, banked.quantity);
    }

    fn report(&self, catalog: &Catalog) -> Report {
        let mut now = self.owned().plus(&self.deposited);
        now.extend(&self.exchange.items);
        now.add(Unit::Item(COINS), self.coffers.iter().sum());
        if let Some(grave) = &self.grave {
            now.extend(&grave.items);
        }
        let items = now
            .minus(&self.start)
            .iter()
            .map(|(unit, quantity)| {
                let (id, doses) = match unit {
                    Unit::Item(id) => (id, None),
                    Unit::Dose(id) => (id, catalog.doses(id)),
                };
                Entry {
                    id,
                    name: catalog.name(id).to_owned(),
                    quantity,
                    doses: doses.map(|doses| Doses {
                        per_item: doses.per_item,
                        drinkable: doses.drinkable,
                        empty: doses.empty,
                    }),
                }
            })
            .collect();
        let mut unseen = Vec::new();
        if !self.stores.contains_key(&BANK) {
            unseen.push("bank".to_owned());
        }
        if self.unchecked_bag {
            unseen.push("looting bag".to_owned());
        }
        let held = [
            ("gravestone", self.grave.as_ref().map(|grave| &grave.items)),
            ("Grand Exchange", Some(&self.exchange.items)),
        ]
        .into_iter()
        .filter_map(|(place, bag)| {
            let items = bag?.iter().count() as i64;
            (items > 0).then(|| Held {
                place: place.to_owned(),
                items,
            })
        })
        .collect();
        Report {
            items,
            unseen,
            held,
        }
    }
}

impl Ledger {
    pub fn new(catalog: Catalog) -> Self {
        Self {
            catalog,
            state: None,
            early: Vec::new(),
        }
    }

    pub fn bank(&mut self, banked: Banked) {
        match &mut self.state {
            Some(state) => state.bank(&self.catalog, banked),
            None => self.early.push(banked),
        }
    }

    pub fn observe(&mut self, seen: &Seen) {
        let catalog = &self.catalog;
        let mut carried = catalog.bag(
            [INVENTORY, WORN]
                .iter()
                .filter_map(|id| seen.containers.get(id))
                .flat_map(|items| pairs(items))
                .chain(seen.pouches.iter().copied()),
        );
        for &(id, doses) in &seen.stored_doses {
            let unit = if catalog.doses(id).is_some() {
                Unit::Dose(id)
            } else {
                Unit::Item(id)
            };
            carried.add(unit, doses);
        }
        let same_account = |state: &State| {
            state.account.is_none() || seen.account.is_none() || state.account == seen.account
        };
        if !self.state.as_ref().is_some_and(same_account) {
            self.state = Some(State::new(seen, carried.clone()));
        }
        if let Some(state) = &mut self.state {
            if state.account.is_none() {
                state.account.clone_from(&seen.account);
            }
            state.observe(catalog, seen, carried);
            for banked in self.early.drain(..) {
                state.bank(catalog, banked);
            }
        }
    }

    pub fn report(&self) -> Option<Report> {
        self.state.as_ref().map(|state| state.report(&self.catalog))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item_catalog::tests::{SHARK_PLACEHOLDER, catalog};

    const SHARK: i32 = 385;
    const COAL: i32 = 453;
    const BONES: i32 = 526;
    const WHIP: i32 = 4151;
    const PRAYER_4: i32 = 2434;
    const PRAYER_3: i32 = 139;
    const VIAL: i32 = 229;

    fn items(list: &[(i32, i32)]) -> Vec<Item> {
        (0..)
            .zip(list)
            .map(|(slot, &(id, quantity))| Item { slot, id, quantity })
            .collect()
    }

    struct Player {
        ledger: Ledger,
        seen: Seen,
    }

    impl Player {
        fn with(inventory: &[(i32, i32)]) -> Self {
            let mut player = Self {
                ledger: Ledger::new(catalog()),
                seen: Seen {
                    tick: 100,
                    account: Some("a".into()),
                    coffers: vec![0],
                    ..Default::default()
                },
            };
            player.carry(inventory).look();
            player
        }

        fn put(&mut self, container: i32, list: &[(i32, i32)]) -> &mut Self {
            self.seen.containers.insert(container, items(list));
            self
        }

        fn carry(&mut self, list: &[(i32, i32)]) -> &mut Self {
            self.put(INVENTORY, list)
        }

        fn take_away(&mut self, container: i32) -> &mut Self {
            self.seen.containers.remove(&container);
            self
        }

        fn look(&mut self) -> &mut Self {
            self.seen.tick += 1;
            self.ledger.observe(&self.seen);
            self.seen.changes.clear();
            self
        }

        fn net(&self) -> Vec<(i32, i64)> {
            let report = self.ledger.report().unwrap();
            report.items.iter().map(|e| (e.id, e.quantity)).collect()
        }

        fn held(&self) -> Vec<(String, i64)> {
            let report = self.ledger.report().unwrap();
            report
                .held
                .into_iter()
                .map(|held| (held.place, held.items))
                .collect()
        }
    }

    #[test]
    fn gains_losses_and_moves_between_worn_and_carried() {
        let mut player = Player::with(&[(SHARK, 1), (SHARK, 1), (WHIP, 1)]);
        assert_eq!(player.net(), []);
        player
            .carry(&[(SHARK, 1), (COAL, 1)])
            .put(WORN, &[(WHIP, 1)])
            .look();
        assert_eq!(player.net(), [(SHARK, -1), (COAL, 1)]);
    }

    #[test]
    fn the_bank_counts_from_its_first_opening() {
        let mut player = Player::with(&[(COAL, 1)]);
        player.carry(&[(COAL, 1), (COAL, 1)]).look();
        assert_eq!(player.ledger.report().unwrap().unseen, ["bank"]);
        player.put(BANK, &[(SHARK, 100), (COAL, 5)]).look();
        assert_eq!(player.net(), [(COAL, 1)], "what was there isn't earned");
        assert!(player.ledger.report().unwrap().unseen.is_empty());
        player
            .carry(&[(SHARK, 1)])
            .put(BANK, &[(SHARK, 99), (COAL, 7)])
            .look();
        assert_eq!(player.net(), [(COAL, 1)], "deposits and withdrawals cancel");
        player.take_away(BANK).carry(&[]).look();
        assert_eq!(
            player.net(),
            [(SHARK, -1), (COAL, 1)],
            "eaten after closing"
        );
    }

    #[test]
    fn a_deposit_read_together_with_the_opening_is_not_taken_for_the_start() {
        let mut player = Player::with(&[(COAL, 1)]);
        let write = |tick, slot, old: (i32, i32), new: (i32, i32), old_known| ItemChange {
            sequence: 0,
            time_ms: 0,
            tick: Some(tick),
            container: BANK,
            slot,
            old_known,
            old_item: old.0,
            old_quantity: old.1,
            new_item: new.0,
            new_quantity: new.1,
        };
        player.seen.changes = vec![
            write(101, 0, (-1, 0), (SHARK, 9), false),
            write(101, 1, (-1, 0), (COAL, 5), true),
            write(102, 1, (COAL, 5), (COAL, 6), true),
        ];
        player.carry(&[]).put(BANK, &[(SHARK, 9), (COAL, 6)]).look();
        assert_eq!(player.net(), []);
    }

    #[test]
    fn placeholders_left_by_a_withdrawal_are_not_items() {
        let mut player = Player::with(&[]);
        player.put(BANK, &[(SHARK, 1)]).look();
        player
            .carry(&[(SHARK, 1)])
            .put(BANK, &[(SHARK_PLACEHOLDER, 1)])
            .look();
        assert_eq!(player.net(), []);
    }

    #[test]
    fn potions_are_spent_by_the_dose_and_storage_counts() {
        let mut player = Player::with(&[(PRAYER_4, 1), (PRAYER_4, 1)]);
        player.carry(&[(PRAYER_3, 1), (VIAL, 1)]).look();
        let report = player.ledger.report().unwrap();
        assert_eq!(player.net(), [(VIAL, 1), (PRAYER_4, -5)]);
        assert_eq!(report.items[1].doses.as_ref().unwrap().per_item, 4);
        player.carry(&[(VIAL, 1)]);
        player.seen.stored_doses = vec![(PRAYER_4, 3)];
        player.look();
        assert_eq!(player.net(), [(VIAL, 1), (PRAYER_4, -5)], "put in storage");
    }

    #[test]
    fn a_deposit_box_puts_items_in_a_bank_not_seen_yet() {
        let mut player = Player::with(&[(COAL, 1), (COAL, 1), (SHARK, 1)]);
        player.seen.open.insert(DEPOSIT_BOX);
        player.look();
        player.carry(&[(SHARK, 1)]).look();
        assert_eq!(player.net(), []);
        player.seen.open.clear();
        player.look();
        player.look();
        player.carry(&[]).look();
        assert_eq!(player.net(), [(SHARK, -1)], "only the box is a deposit");
        player.put(BANK, &[(COAL, 12)]).look();
        assert_eq!(player.net(), [(SHARK, -1)]);
        player.put(BANK, &[(COAL, 10)]).look();
        assert_eq!(player.net(), [(SHARK, -1), (COAL, -2)]);
    }

    #[test]
    fn a_deposit_box_puts_items_in_a_bank_seen_before() {
        let mut player = Player::with(&[(COAL, 1)]);
        player.put(BANK, &[(COAL, 5)]).look();
        player.take_away(BANK).look();
        player.seen.open.insert(DEPOSIT_BOX);
        player.carry(&[]).look();
        assert_eq!(player.net(), []);
        player.seen.open.clear();
        player.put(BANK, &[(COAL, 6)]).look();
        assert_eq!(player.net(), []);
    }

    fn banked(id: i32, quantity: i64) -> Banked {
        Banked { id, quantity }
    }

    #[test]
    fn a_script_banks_items_into_a_bank_not_seen_yet() {
        let mut player = Player::with(&[]);
        player.ledger.bank(banked(BONES, 8));
        assert_eq!(player.net(), [(BONES, 8)]);
        player.put(BANK, &[(BONES, 20)]).look();
        assert_eq!(player.net(), [(BONES, 8)]);
        player.put(BANK, &[(BONES, 21)]).look();
        assert_eq!(player.net(), [(BONES, 9)]);
    }

    #[test]
    fn a_script_banks_items_into_a_bank_seen_before() {
        let mut player = Player::with(&[]);
        player.put(BANK, &[(BONES, 5)]).look();
        player.take_away(BANK).look();
        player.ledger.bank(banked(BONES, 3));
        assert_eq!(player.net(), [(BONES, 3)]);
        player.put(BANK, &[(BONES, 8)]).look();
        assert_eq!(player.net(), [(BONES, 3)]);
        player.ledger.bank(banked(BONES, -2));
        assert_eq!(player.net(), [(BONES, 1)]);
        player.put(BANK, &[(BONES, 6)]).look();
        assert_eq!(player.net(), [(BONES, 1)], "taken out where it wasn't seen");
    }

    #[test]
    fn banked_items_before_the_first_look_wait_for_it() {
        let mut ledger = Ledger::new(catalog());
        ledger.bank(banked(BONES, 2));
        assert!(ledger.report().is_none());
        ledger.observe(&Seen {
            tick: 100,
            account: Some("a".into()),
            coffers: vec![0],
            ..Default::default()
        });
        let report = ledger.report().unwrap();
        let net: Vec<_> = report.items.iter().map(|e| (e.id, e.quantity)).collect();
        assert_eq!(net, [(BONES, 2)]);
    }

    #[test]
    fn a_death_is_not_a_loss_until_the_grave_is_gone() {
        let mut player = Player::with(&[(WHIP, 1), (SHARK, 1), (SHARK, 1)]);
        player.carry(&[]).look();
        player.seen.grave = true;
        player.look();
        assert_eq!(player.net(), []);
        assert_eq!(player.held(), [("gravestone".to_owned(), 2)]);
        player.seen.tick += 100;
        player.carry(&[(WHIP, 1)]).look();
        assert_eq!(player.net(), [], "taking some back doesn't count twice");
        player.put(GRAVE, &[(SHARK, 1), (SHARK, 1)]).look();
        assert_eq!(player.net(), []);
        player.take_away(GRAVE).look();
        player.seen.grave = false;
        player.look();
        assert_eq!(player.net(), [(SHARK, -2)], "an expired grave is a loss");
        assert!(player.held().is_empty());
    }

    #[test]
    fn a_grave_from_before_the_run_is_not_earned() {
        let mut opened = Player::with(&[]);
        opened.ledger = Ledger::new(catalog());
        opened.seen.grave = true;
        opened.look();
        opened.put(GRAVE, &[(WHIP, 1)]).look();
        assert_eq!(opened.net(), []);
        opened.take_away(GRAVE).carry(&[(WHIP, 1)]);
        opened.seen.grave = false;
        opened.look();
        assert_eq!(opened.net(), []);

        let mut looted = Player::with(&[]);
        looted.ledger = Ledger::new(catalog());
        looted.seen.grave = true;
        looted.look();
        looted.seen.grave = false;
        looted.carry(&[(WHIP, 1)]).look();
        assert_eq!(looted.net(), []);
    }

    #[test]
    fn coins_in_a_coffer_are_spent_only_when_they_drain() {
        let mut player = Player::with(&[(COINS, 1000)]);
        player.seen.coffers = vec![600];
        player.carry(&[(COINS, 400)]).look();
        assert_eq!(player.net(), []);
        player.seen.coffers = vec![450];
        player.look();
        assert_eq!(player.net(), [(COINS, -150)]);
        player.seen.coffers = vec![5000];
        player.look();
        assert_eq!(player.net(), [(COINS, -150)], "a late read isn't earned");
    }

    #[test]
    fn an_exchange_offer_is_neither_spent_nor_earned_until_it_trades() {
        let offer = |left| {
            Some(vec![Offer {
                buying: true,
                id: COAL,
                quantity: 10,
                price: 100,
                left,
            }])
        };
        let mut player = Player::with(&[(COINS, 5000)]);
        player.seen.open.insert(EXCHANGE);
        player.seen.offers = Some(Vec::new());
        player.look();
        player.carry(&[(COINS, 4000)]).look();
        player.seen.offers = offer(1.0);
        player.look();
        player.seen.tick += OFFER_TICKS;
        player.look();
        assert_eq!(player.net(), []);
        assert_eq!(player.held(), [("Grand Exchange".to_owned(), 1)]);
        player.seen.offers = offer(0.0);
        player.carry(&[(COINS, 4000), (COAL, 10)]).look();
        assert_eq!(player.net(), [(COAL, 10), (COINS, -1000)]);
        assert!(player.held().is_empty());
    }

    #[test]
    fn a_canceled_exchange_offer_costs_nothing() {
        let mut player = Player::with(&[(COINS, 5000)]);
        player.seen.open.insert(EXCHANGE);
        player.look();
        player.carry(&[(COINS, 4000)]).look();
        player.carry(&[(COINS, 5000)]).look();
        assert_eq!(player.net(), []);
        assert!(player.held().is_empty());
    }

    #[test]
    fn a_looting_bag_counts_once_it_was_checked() {
        let mut player = Player::with(&[(11941, 1), (BONES, 1)]);
        assert_eq!(
            player.ledger.report().unwrap().unseen,
            ["bank", "looting bag"]
        );
        player.put(LOOTING_BAG, &[(COAL, 3)]).look();
        assert_eq!(player.ledger.report().unwrap().unseen, ["bank"]);
        player
            .carry(&[(11941, 1)])
            .put(LOOTING_BAG, &[(COAL, 3), (BONES, 1)])
            .look();
        assert_eq!(player.net(), []);
    }

    #[test]
    fn a_checked_looting_bag_without_contents_is_empty() {
        let mut player = Player::with(&[(11941, 1)]);
        player.seen.open.insert(LOOTING_BAG_WINDOW);
        player.look();
        assert!(!player.ledger.report().unwrap().unseen.is_empty());
        player.look();
        assert_eq!(player.ledger.report().unwrap().unseen, ["bank"]);
        player.put(LOOTING_BAG, &[(COAL, 2)]).look();
        assert_eq!(player.net(), [(COAL, 2)], "filled since then");
    }

    #[test]
    fn a_bag_emptied_into_the_bank_is_not_counted_twice() {
        let mut player = Player::with(&[(11941, 1)]);
        player.put(LOOTING_BAG, &[(COAL, 3)]).look();
        player.take_away(LOOTING_BAG).put(BANK, &[(COAL, 1)]).look();
        player.put(BANK, &[(COAL, 4)]).look();
        assert_eq!(player.net(), []);
        player.put(BANK, &[(COAL, 6)]).look();
        assert_eq!(player.net(), [(COAL, 2)]);
    }

    #[test]
    fn another_account_starts_over() {
        let mut player = Player::with(&[(SHARK, 1)]);
        player.carry(&[(COAL, 1)]).look();
        assert_eq!(player.net().len(), 2);
        player.seen.account = Some("b".into());
        player.carry(&[(WHIP, 1)]).look();
        assert_eq!(player.net(), []);
    }

    #[test]
    fn the_line_round_trips() {
        let mut player = Player::with(&[(PRAYER_4, 1)]);
        player.carry(&[(COAL, 2)]).look();
        let report = player.ledger.report().unwrap();
        let text = line(&report);
        assert_eq!(parse(text.strip_prefix(PREFIX).unwrap()), Some(report));
        assert_eq!(parse("[]"), None);
    }

    #[test]
    fn lines_of_older_releases_still_parse() {
        let old = r#"{"items":[{"id":995,"name":"Coins","quantity":5,"stackable":true,"doses":null}],"unseen":[],"held":[]}"#;
        assert_eq!(parse(old).unwrap().items[0].quantity, 5);
    }
}
