use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use decode::{
    account::{
        Asked, Change, Field, Group, Limits, Note, Numbered, Page, Pick, Toggle, Travel,
        TravelChange,
    },
    state::{account_name, total_level, varp},
    world_select::{current_world, MEMBERSHIP_DAYS},
};
use ipc::{
    read::{client, game_state_in},
    state::game_state,
};

use super::{
    super::{
        agent_log::now_ms,
        name,
        own::{OwnMemory, LAYOUT},
    },
    controls::{Face, Font, Image, Label, Tabs},
    external::{self, Received},
    panel::{Panel, TAB_MARGIN},
    typing, worlds, Icon, Picture, Plugin,
};

pub const NAME: &str = "Account Settings";

type Tab = (&'static str, Icon<'static>, fn(&mut Panel, &Shown));

const TABS: [Tab; 4] = [
    (
        "Account",
        include_bytes!("../../../assets/account.bin"),
        account_tab,
    ),
    (
        "House",
        include_bytes!("../../../assets/house.bin"),
        house_tab,
    ),
    (
        "Transport",
        include_bytes!("../../../assets/transportation.bin"),
        transportation_tab,
    ),
    (
        "Worlds",
        include_bytes!("../../../assets/worlds.bin"),
        worlds_tab,
    ),
];

const FOLLOW_MS: u64 = 100;
const PIN_LENGTH: usize = 4;
const HASH_SHOWN: usize = 12;
const SECTION_GAP: i32 = 12;
const GAP: i32 = 4;
const NOTE_MARGIN: i32 = 16;
const PROBLEM_COLOR: i32 = 0xff_5040;

static OPEN: Tabs = Tabs::new();
static STATE: Mutex<State> = Mutex::new(State::new());

struct State {
    next_check: u64,
    session: u64,
    last_number: u64,
    account: Option<String>,
    pending: Vec<Numbered>,
    page: Option<Page>,
    membership_days: Option<i32>,
    total_level: Option<i32>,
    world: Option<i32>,
    connected: bool,
    pin: String,
    published: Option<Asked>,
}

struct Shown {
    page: Page,
}

enum View {
    LoggedOut,
    Unreachable,
    Loading,
    Ready(Box<Shown>),
}

impl State {
    const fn new() -> Self {
        Self {
            next_check: 0,
            session: 0,
            last_number: 0,
            account: None,
            pending: Vec::new(),
            page: None,
            membership_days: None,
            total_level: None,
            world: None,
            connected: false,
            pin: String::new(),
            published: None,
        }
    }

    fn start(&mut self) {
        if self.session == 0 {
            let since = SystemTime::now().duration_since(UNIX_EPOCH);
            self.session = since.map_or(1, |since| since.as_millis() as u64);
            self.last_number = self.session;
        }
    }

    fn log_in(&mut self, account: Option<String>) {
        if self.account != account {
            self.account = account;
            self.pin.clear();
        }
    }

    fn receive(&mut self, received: Received<Page>) {
        self.connected = received.connected;
        if !self.connected {
            self.pending.clear();
            self.page = None;
        }
        if let Some(page) = received.sent {
            self.pending.retain(|change| change.number > page.answered);
            self.page = Some(page);
        }
    }

    fn change(&mut self, change: Change) {
        let Some(account) = self.account.clone().filter(|_| self.connected) else {
            return;
        };
        self.last_number += 1;
        self.pending.push(Numbered {
            number: self.last_number,
            account,
            change,
        });
        self.next_check = 0;
    }

    fn asked(&self, open: bool) -> Asked {
        Asked {
            session: self.session,
            account: self.account.clone(),
            open,
            changes: self.pending.clone(),
        }
    }

    fn read_limits(&mut self) {
        let Some(layout) = LAYOUT.get() else {
            return;
        };
        self.membership_days = varp(&OwnMemory, layout, MEMBERSHIP_DAYS);
        self.world = current_world(&OwnMemory, layout);
        self.total_level =
            client(&OwnMemory, layout).and_then(|client| total_level(&OwnMemory, layout, client));
    }

    fn limits(&self, page: &Page) -> Limits {
        let on_members_world = page
            .worlds
            .iter()
            .any(|world| world.members && Some(world.id) == self.world);
        Limits::new(self.membership_days, on_members_world, self.total_level)
    }

    fn view(&self) -> View {
        let Some(account) = &self.account else {
            return View::LoggedOut;
        };
        if !self.connected {
            return View::Unreachable;
        }
        let page = self.page.as_ref().filter(|page| page.account == *account);
        let Some(mut page) = page.cloned() else {
            return View::Loading;
        };
        for pending in &self.pending {
            if pending.account == *account {
                page.preview(&pending.change);
            }
        }
        page.bar_worlds(self.limits(&page));
        View::Ready(Box::new(Shown { page }))
    }
}

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn logged_in_account(before: Option<String>) -> Option<String> {
    let layout = LAYOUT.get()?;
    let state = game_state_in(&OwnMemory, layout, client(&OwnMemory, layout)?);
    if state == Some(game_state::LOADING) {
        return before;
    }
    account_name(&OwnMemory, layout)
}

pub fn follow(open: bool) {
    let mut state = state();
    let now = now_ms();
    if now < state.next_check {
        return;
    }
    state.next_check = now + FOLLOW_MS;
    state.start();
    let before = state.account.clone();
    state.log_in(logged_in_account(before));
    if open {
        state.read_limits();
    }
    state.receive(external::account_page());
    let asked = state.asked(open);
    if state.published.as_ref() != Some(&asked) && external::ask_account(&asked) {
        state.published = Some(asked);
    }
}

fn send(change: Change) {
    state().change(change);
}

fn save_pin() {
    let mut state = state();
    if state.pin.len() == PIN_LENGTH {
        let pin = std::mem::take(&mut state.pin);
        state.change(Change::Pin(pin));
        drop(state);
        typing::stop();
    }
}

fn remove_pin() {
    let mut state = state();
    state.pin.clear();
    state.change(Change::Pin(String::new()));
}

pub struct AccountSettings;

impl Plugin for AccountSettings {
    fn name(&self) -> &str {
        NAME
    }

    fn icon(&self) -> Picture<'_> {
        Picture::Own(include_bytes!("../../../assets/account_settings.bin"))
    }

    fn draw(&self, panel: &mut Panel) {
        let view = state().view();
        let shown = match view {
            View::LoggedOut => return notice(panel, "Log in to see this account's settings."),
            View::Unreachable => return notice(
                panel,
                "These settings can't be reached. Load the agent again from the VOLCREN loader.",
            ),
            View::Loading => return notice(panel, "Loading..."),
            View::Ready(shown) => shown,
        };
        panel.gap(NOTE_MARGIN);
        panel.note(
            "These settings are unique to each account. If you use VOLCREN on multiple accounts, you should configure each one.",
        );
        panel.gap(NOTE_MARGIN);
        let selected = TABS[OPEN.selected()].0;
        let faces = TABS.map(|(name, icon, _)| {
            let icon = Image::own(icon);
            let face = if name == selected {
                Face::both(icon, Label::new(name).font(Font::Small))
            } else {
                Face::icon(icon)
            };
            (name, face)
        });
        let (_, _, draw) = TABS[panel.tabs(&OPEN, &faces, |_| {})];
        panel.gap(TAB_MARGIN);
        if let Some(problem) = &shown.page.problem {
            panel.paragraph(Label::new(problem.as_str()).color(PROBLEM_COLOR));
            panel.gap(GAP);
        }
        if !shown.page.locked {
            draw(panel, &shown);
        }
    }
}

fn notice(panel: &mut Panel, text: &str) {
    panel.gap(GAP);
    panel.paragraph(Label::new(text));
}

fn account_tab(panel: &mut Panel, Shown { page }: &Shown) {
    panel.header("Account");
    panel.value("Name", &name::unless_hidden().unwrap_or_default());
    let (start, _) = page.hash.split_at_checked(HASH_SHOWN).unwrap_or_default();
    panel.value("Hash", &format!("{start}..."));
    let (first, second) = page
        .hash
        .split_at_checked(page.hash.len() / 2)
        .unwrap_or_default();
    panel.tooltip(&format!("{first}\n{second}"));
    panel.gap(SECTION_GAP);
    panel.header("Bank PIN");
    if page.pin_ready {
        pin_controls(panel, page.pin_saved);
    } else {
        panel.paragraph(Label::new(
            "Open the VOLCREN loader once on this computer to be able to save a PIN.",
        ));
    }
    panel.gap(SECTION_GAP);
    panel.header("Lamps");
    panel.label("Skill:");
    pick(panel, "Lamp skill", &page.lamp_skill, Field::LampSkill);
    panel.tooltip("What a random event's lamp is spent on.");
}

fn pin_controls(panel: &mut Panel, saved: bool) {
    let typed = state().pin.clone();
    panel.value("Saved", if saved { "Yes" } else { "No" });
    panel.gap(GAP);
    let name = if saved { "New PIN" } else { "PIN" };
    let change = |typed: &str| typed.clone_into(&mut state().pin);
    panel.digits(name, &typed, PIN_LENGTH, change, save_pin);
    panel.tooltip("4 digits. It is stored encrypted on this computer and never shown again.");
    panel.columns(2, |panel, column| {
        if column == 0 && typed.len() == PIN_LENGTH {
            panel.button(Face::text("Save"), "Save PIN", save_pin);
        } else if column == 1 && saved {
            panel.button(Face::text("Remove"), "Remove PIN", remove_pin);
        }
    });
}

fn house_tab(panel: &mut Panel, Shown { page }: &Shown) {
    panel.paragraph(Label::new(
        "What this account's house has, so scripts can use it before they go inside.",
    ));
    panel.gap(GAP);
    let read = "Read from my house";
    panel.button(Face::text(read), read, || send(Change::ReadHouse));
    panel.tooltip("Stand inside your own house. A friend's would be read as yours.");
    if let Some(Note { text, problem }) = &page.house_note {
        let note = Label::new(text.as_str());
        panel.paragraph(if *problem {
            note.color(PROBLEM_COLOR)
        } else {
            note
        });
    }
    panel.gap(SECTION_GAP);
    panel.header("Furniture");
    panel.columns(2, |panel, column| {
        let (label, choices, field) = if column == 0 {
            ("Jewellery box", &page.jewellery_box, Field::JewelleryBox)
        } else {
            ("Spellbook altar", &page.altar, Field::Altar)
        };
        panel.label(format!("{label}:"));
        pick(panel, label, choices, field);
    });
    panel.gap(GAP);
    toggles(panel, &page.house, Group::House);
}

fn transportation_tab(panel: &mut Panel, Shown { page }: &Shown) {
    panel.header("Data");
    travel_data(panel, &page.travel);
    panel.gap(SECTION_GAP);
    panel.header("Fairy rings");
    panel.label("Preferred way to a ring:");
    pick(panel, "Fairy ring way", &page.fairy_ring, Field::FairyRing);
    panel.tooltip("Scripts take the quickest way when this one can't be used.");
    panel.gap(SECTION_GAP);
    panel.header("Allowed");
    panel.paragraph(Label::new(
        "What scripts may use to get around on this account. A script that needs one that is off stops and says so.",
    ));
    panel.gap(GAP);
    toggles(panel, &page.transports, Group::Transports);
}

fn worlds_tab(panel: &mut Panel, Shown { page }: &Shown) {
    worlds::draw(panel, page, |ids, on| send(Change::Worlds(ids, on)));
}

fn travel_data(panel: &mut Panel, data: &Travel) {
    panel.label(Label::new(format!("Version: <col=ffffff>{}", data.version)).font(Font::Small));
    panel.tooltip("The routes scripts use to get around, shared by all your accounts. New ones are looked for once a day.");
    panel.gap(GAP);
    if data.busy {
        panel.label("Working...");
        return;
    }
    panel.columns(2, |panel, column| {
        if column == 0 {
            panel.button(Face::text("Update"), "Update the data", || {
                send(Change::Travel(TravelChange::Update))
            });
        } else if data.can_roll_back {
            panel.button(Face::text("Roll back"), "Roll back the data", || {
                send(Change::Travel(TravelChange::RollBack))
            });
            panel.tooltip("Goes back to the version before this one, if this one causes trouble.");
        }
    });
    if !data.message.is_empty() {
        panel.paragraph(Label::new(data.message.as_str()));
    }
}

fn pick(panel: &mut Panel, name: &str, pick: &Pick, field: Field) {
    let labels: Vec<&str> = pick.options.iter().map(|o| o.label.as_str()).collect();
    let ids: Vec<String> = pick.options.iter().map(|o| o.id.clone()).collect();
    panel.dropdown(name, &labels, pick.picked, move |index| {
        if let Some(id) = ids.get(index) {
            send(Change::Pick(field, id.clone()));
        }
    });
}

fn toggles(panel: &mut Panel, toggles: &[Toggle], group: Group) {
    for toggle in toggles {
        let id = toggle.id.clone();
        panel.checkbox(toggle.label.as_str(), toggle.on, move |on| {
            send(Change::Toggle(group, id.clone(), on))
        });
        panel.gap(GAP / 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connected(account: &str) -> State {
        let mut state = State::new();
        state.start();
        state.log_in(Some(account.into()));
        state.receive(answered(account, 0));
        state
    }

    fn answered(account: &str, answered: u64) -> Received<Page> {
        Received {
            connected: true,
            sent: Some(Page {
                account: account.into(),
                answered,
                ..Page::default()
            }),
        }
    }

    fn pin_shown(state: &State) -> Option<bool> {
        match state.view() {
            View::Ready(shown) => Some(shown.page.pin_saved),
            _ => None,
        }
    }

    #[test]
    fn a_change_is_kept_until_it_is_answered() {
        let mut state = connected("one");
        state.change(Change::Pin("1234".into()));
        let number = state.pending[0].number;
        assert_eq!(pin_shown(&state), Some(true));
        state.receive(answered("one", number - 1));
        assert_eq!(state.asked(true).changes.len(), 1);
        state.receive(answered("one", number));
        assert!(state.asked(true).changes.is_empty());
        assert_eq!(pin_shown(&state), Some(false));
    }

    #[test]
    fn another_account_never_shows_the_last_ones_settings_or_typed_pin() {
        let mut state = connected("one");
        state.pin = "12".into();
        state.log_in(Some("two".into()));
        assert!(state.pin.is_empty());
        assert!(matches!(state.view(), View::Loading));
        state.log_in(None);
        assert!(matches!(state.view(), View::LoggedOut));
    }

    #[test]
    fn nothing_is_kept_or_taken_when_nobody_can_answer() {
        let mut state = connected("one");
        state.change(Change::Pin("1234".into()));
        state.receive(Received::default());
        assert!(state.pending.is_empty());
        assert!(matches!(state.view(), View::Unreachable));
        state.change(Change::Pin("1234".into()));
        assert!(state.pending.is_empty());
    }
}
