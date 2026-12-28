use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ClientState {
    Unloaded,
    Running,
    Failed,
    Idle,
}

impl Page {
    pub(super) fn client(self) -> Option<u32> {
        match self {
            Self::Client(pid) | Self::Queue(pid) | Self::Development(pid, _) => Some(pid),
            _ => None,
        }
    }
}

impl LoaderApp {
    pub(super) fn go(&mut self, page: Page, run: Option<u64>) {
        self.page = page;
        let section = match page {
            Page::Store(section) => Some(section),
            Page::Script => self.shown_script().map(Section::of),
            _ => None,
        };
        if let Some(section) = section {
            self.open_section(section);
        }
        if run.is_some() {
            self.active_run = run;
        }
        self.sidebar_open = false;
        self.queue_sidebar_open = false;
    }

    pub(super) fn open_section(&mut self, section: Section) {
        if self.store.open(section) {
            self.chrome.script_list.reset();
        }
    }

    pub(super) fn shown_script(&self) -> Option<&StoreScript> {
        let id = self.open_script.as_ref()?;
        self.store.scripts.iter().find(|script| &script.id == id)
    }

    pub(super) fn page_client(&self) -> Option<u32> {
        match self.page {
            Page::Run(_) => self.run().and_then(Run::pid),
            page => page.client(),
        }
    }

    pub(super) fn detected(&self, pid: u32) -> Option<&Target> {
        self.targets.iter().find(|t| t.client.pid == pid)
    }

    pub(super) fn client_loaded(&self, pid: u32) -> bool {
        self.target_of(pid)
            .is_some_and(|t| t.client.loaded.is_some() && t.client.is_64bit)
    }

    pub(super) fn runs_on(&self, pid: u32) -> impl Iterator<Item = &Run> {
        self.runs.iter().filter(move |r| r.pid() == Some(pid))
    }

    pub(super) fn live_run_on(&self, pid: u32) -> Option<&Run> {
        self.runs_on(pid).filter(|r| r.is_live()).last()
    }

    pub(super) fn ended_runs_on(&self, pid: u32) -> impl Iterator<Item = &Run> {
        self.runs_on(pid).filter(|r| !r.is_live())
    }

    pub(super) fn queue_on(&self, pid: u32) -> Option<&crate::queue::Runner> {
        self.queue_runners.iter().find(|r| r.pid == pid)
    }

    pub(super) fn client_busy(&self, pid: u32) -> bool {
        self.live_run_on(pid).is_some() || self.queue_on(pid).is_some()
    }

    pub(super) fn client_state(&self, pid: u32) -> ClientState {
        if !self.client_loaded(pid) {
            ClientState::Unloaded
        } else if self.queue_on(pid).is_some() || self.runs_on(pid).any(Run::is_running) {
            ClientState::Running
        } else if self
            .ended_runs_on(pid)
            .max_by_key(|r| r.ended)
            .is_some_and(Run::failed)
        {
            ClientState::Failed
        } else {
            ClientState::Idle
        }
    }

    pub(super) fn select_client(&mut self, pid: u32) {
        self.focus_client = Some(pid);
        let running = self.runs_on(pid).filter(|r| r.is_running()).last();
        match running.map(|r| r.id) {
            Some(id) => self.go(Page::Run(RunPage::Overview), Some(id)),
            None => self.go(Page::Client(pid), None),
        }
    }

    pub(super) fn follow_new_run(&mut self) {
        let new = std::mem::replace(&mut self.followed_runs, self.next_run)..self.next_run;
        if !matches!(self.page, Page::Run(_)) {
            return;
        }
        let Some(pid) = self.run().filter(|r| !r.is_live()).and_then(Run::pid) else {
            return;
        };
        let started = self
            .runs_on(pid)
            .filter(|r| new.contains(&r.id) && r.is_running() && r.history && r.notify)
            .last()
            .map(|r| r.id);
        if started.is_some() {
            self.go(Page::Run(RunPage::Overview), started);
        }
    }

    pub(super) fn selected_client(&self) -> Option<u32> {
        let listed = self.listed_clients();
        self.focus_client
            .filter(|pid| listed.contains(pid))
            .or_else(|| {
                listed
                    .iter()
                    .copied()
                    .find(|&pid| self.target_of(pid).is_some_and(|t| t.client.is_64bit))
            })
            .or_else(|| listed.first().copied())
    }

    pub(super) fn client_page(&self) -> Page {
        self.selected_client().map_or(Page::NoClient, Page::Client)
    }

    pub(super) fn client_supported(&self) -> bool {
        self.selected_client()
            .is_some_and(|pid| self.client_loaded(pid))
    }

    pub(super) fn listed_clients(&self) -> Vec<u32> {
        let mut pids: Vec<u32> = self.targets.iter().map(|t| t.client.pid).collect();
        for pid in self
            .runs
            .iter()
            .filter(|r| r.is_running())
            .filter_map(Run::pid)
        {
            if !pids.contains(&pid) {
                pids.push(pid);
            }
        }
        pids
    }

    pub(super) fn page_shown(&self, page: Page) -> bool {
        let idle = |pid: u32| self.client_loaded(pid) && !self.client_busy(pid);
        match page {
            Page::Client(pid) => self.listed_clients().contains(&pid),
            Page::NoClient => self.listed_clients().is_empty(),
            Page::Script => self.open_script.is_some(),
            Page::Queue(pid) => idle(pid) || self.queue_on(pid).is_some(),
            Page::Development(pid, _) => self.client_loaded(pid),
            Page::Run(RunPage::Overview) => self.run().is_some(),
            Page::Run(RunPage::Tools(_)) => self.run().is_some_and(Run::is_live),
            Page::Account(index, _) => index < crate::script::read(&self.accounts).names().len(),
            Page::Settings(SettingsTab::Admin) => self.auth.me().is_some_and(Me::is_admin),
            Page::History
            | Page::Running
            | Page::Store(_)
            | Page::Editor
            | Page::Terminal
            | Page::Accounts
            | Page::Feedback(_)
            | Page::Inbox
            | Page::Antiban
            | Page::Settings(_) => true,
        }
    }

    pub(super) fn repair_page(&mut self) {
        if self.page_shown(self.page) {
            return;
        }
        if let Page::Run(_) = self.page
            && self.run().is_some()
        {
            self.page = Page::Run(RunPage::Overview);
            return;
        }
        self.page = self.client_page();
    }

    pub(super) fn context_run(&self) -> Option<u64> {
        if let Page::Run(_) = self.page {
            return self.active_run;
        }
        let pid = self.page.client()?;
        self.live_run_on(pid)
            .or_else(|| self.runs_on(pid).last())
            .map(|r| r.id)
    }

    pub(super) fn wake_for_icons(&self) {
        if self.icons.due(Instant::now()) && self.icon_target().is_some() {
            self.wake.wake();
        }
    }

    pub(super) fn icon_target(&self) -> Option<&Target> {
        loaded_in(&self.targets, self.focus_client)
            .or_else(|| self.targets.iter().find(|t| t.client.loaded.is_some()))
    }

    pub(super) fn dev_of(&mut self, pid: u32) -> Option<&mut Inspectors> {
        if self.dev.pid == Some(pid) {
            Some(&mut self.dev)
        } else {
            self.parked_dev.get_mut(&pid)
        }
    }

    pub(super) fn show_dev(&mut self, pid: u32) {
        if self.dev.pid == Some(pid) {
            return;
        }
        let next = self
            .parked_dev
            .remove(&pid)
            .unwrap_or_else(|| Inspectors::new(Some(pid)));
        let parked = std::mem::replace(&mut self.dev, next);
        if let Some(old) = parked.pid {
            self.parked_dev.insert(old, parked);
        }
    }

    pub(super) fn forget_gone_clients(&mut self) {
        let listed = self.listed_clients();
        self.parked_dev.retain(|pid, _| listed.contains(pid));
        if self.dev.pid.is_some_and(|pid| !listed.contains(&pid)) {
            self.dev = Inspectors::new(None);
        }
        if self.focus_client.is_some_and(|pid| !listed.contains(&pid)) {
            self.focus_client = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::super::sessions::{fake_run, running};
    use super::*;

    fn app(cx: &mut TestAppContext) -> LoaderApp {
        cx.update(|cx| {
            let mut app = LoaderApp::new(
                crate::storage::Storage::at(None),
                Config::from_env(),
                update::Instance::none(),
                Wake::default(),
                None,
                Chrome::new(cx),
            );
            super::super::clients::populated(&mut app);
            app
        })
    }

    #[gpui_kit::test]
    fn a_client_offers_pages_by_its_state(cx: &mut TestAppContext) {
        let mut app = app(cx);
        assert!(app.page_shown(Page::Queue(4120)));
        assert!(!app.page_shown(Page::Development(5388, DevTab::Tools)));
        fake_run(&mut app, 4120, "Miner", running(false), None, 3);
        assert_eq!(app.client_state(4120), ClientState::Running);
        assert!(!app.page_shown(Page::Queue(4120)));
        assert!(app.page_shown(Page::Development(4120, DevTab::Tools)));
        app.page = Page::Queue(4120);
        app.repair_page();
        assert_eq!(app.page, Page::Client(4120));
        if let Some(script) = app.runs[0].script.as_mut() {
            script.finish_now();
        }
        app.runs[0].finished = Some((Err("boom".into()), false));
        assert_eq!(app.client_state(4120), ClientState::Failed);
        assert!(app.page_shown(Page::Queue(4120)));
        assert_eq!(app.client_state(5388), ClientState::Unloaded);
    }

    #[gpui_kit::test]
    fn selecting_a_client_opens_its_running_script(cx: &mut TestAppContext) {
        let mut app = app(cx);
        let ended = ended_run(&mut app, None);
        app.select_client(4120);
        assert_eq!(app.page, Page::Client(4120));

        fake_run(&mut app, 4120, "Fisher", running(false), None, 3);
        let live = app.runs.last().unwrap().id;
        app.active_run = Some(ended);
        app.select_client(5388);
        assert_eq!(app.page, Page::Client(5388));
        app.select_client(4120);
        assert_eq!(app.page, Page::Run(RunPage::Overview));
        assert_eq!(app.active_run, Some(live));
    }

    #[gpui_kit::test]
    fn a_finished_run_s_page_moves_on_to_the_next_run_of_its_client(cx: &mut TestAppContext) {
        let mut app = app(cx);
        let start = |app: &mut LoaderApp, pid| {
            fake_run(app, pid, "Fisher", running(false), None, 0);
            app.runs.last().unwrap().id
        };
        let overview = Page::Run(RunPage::Overview);
        let ended = ended_run(&mut app, None);
        app.go(overview, Some(ended));
        app.follow_new_run();
        assert_eq!(app.active_run, Some(ended));

        start(&mut app, 5388);
        app.follow_new_run();
        assert_eq!(app.active_run, Some(ended), "another client's run");

        start(&mut app, 4120);
        app.runs.last_mut().unwrap().history = false;
        app.follow_new_run();
        assert_eq!(app.active_run, Some(ended), "a short snippet");

        let next = start(&mut app, 4120);
        app.follow_new_run();
        assert_eq!((app.page, app.active_run), (overview, Some(next)));

        start(&mut app, 4120);
        app.follow_new_run();
        assert_eq!(app.active_run, Some(next), "the shown run is still going");

        app.go(overview, Some(ended));
        app.follow_new_run();
        assert_eq!(app.active_run, Some(ended), "reopened by the user");

        app.go(Page::History, None);
        start(&mut app, 4120);
        app.follow_new_run();
        assert_eq!(app.page, Page::History);
    }

    #[gpui_kit::test]
    fn a_closed_client_leaves_the_list_once_its_run_ends(cx: &mut TestAppContext) {
        let mut app = app(cx);
        fake_run(&mut app, 4120, "Miner", running(false), None, 3);
        app.targets.retain(|t| t.client.pid != 4120);
        assert!(app.listed_clients().contains(&4120));
        if let Some(script) = app.runs[0].script.as_mut() {
            script.finish_now();
        }
        app.runs[0].finished = Some((Ok(()), false));
        assert!(!app.listed_clients().contains(&4120));
        assert_eq!(app.runs.len(), 1);
    }

    #[gpui_kit::test]
    fn an_unload_frees_the_buttons_while_its_rescan_runs(cx: &mut TestAppContext) {
        let mut app = app(cx);
        app.busy = true;
        app.tx
            .send(Event::Unloaded {
                pid: 4120,
                result: Ok(()),
            })
            .unwrap();
        app.handle_events();
        assert!(!app.busy);
        assert!(app.scanning);
        app.tx.send(Event::Scanned(Scan::default())).unwrap();
        app.handle_events();
        assert!(!app.busy && !app.scanning);
    }

    fn ended_run(app: &mut LoaderApp, store: Option<(i64, i64, i64)>) -> u64 {
        fake_run(app, 4120, "Miner", running(false), store, 3);
        let run = app.runs.last_mut().unwrap();
        if let Some(script) = run.script.as_mut() {
            script.finish_now();
        }
        run.finished = Some((Ok(()), false));
        run.id
    }

    fn listed(settings: serde_json::Value) -> session::Restart {
        session::Restart {
            me: super::super::snapshots::me(),
            script: super::super::store_page::fake_script("Miner", 240_000),
            manifest: Some(crate::api::models::ScriptManifest {
                revision: 4,
                manifest: settings,
            }),
        }
    }

    #[gpui_kit::test]
    fn a_restarted_store_script_waits_with_the_settings_it_ran_with(cx: &mut TestAppContext) {
        let mut app = app(cx);
        let old = ended_run(&mut app, Some((180_000, 0, 0)));
        let spec = serde_json::json!({
            "fields": [{ "id": "ore", "type": "text", "label": "Ore", "default": "Iron" }]
        });
        let ran_with = serde_json::json!({ "ore": "Coal" });
        let mut form = crate::form::Form::new(spec.clone(), ran_with.as_object());
        form.title = "Miner".into();
        app.run_by_id_mut(old).unwrap().form = Some(form);

        app.restart_listed(old, listed(serde_json::json!({ "settings": spec })));

        let waiting = app.run().unwrap();
        let id = waiting.id;
        assert_ne!(id, old);
        assert!(waiting.is_configuring());
        assert_eq!(
            serde_json::Value::Object(waiting.form.as_ref().unwrap().remembered()),
            ran_with
        );
        assert_eq!(app.page, Page::Run(RunPage::Tools(ToolsTab::Settings)));
        assert_eq!(app.starting, None);
        assert_eq!(app.replaced_price(id), Some(180_000));

        app.close_replaced(id);
        assert!(app.run_by_id(old).is_none());
        assert_eq!(app.active_run, Some(id));
    }

    #[gpui_kit::test]
    fn a_restarted_script_without_settings_still_waits_for_start(cx: &mut TestAppContext) {
        let mut app = app(cx);
        let old = ended_run(&mut app, Some((180_000, 0, 0)));
        app.restart_listed(old, listed(serde_json::json!({})));
        assert!(app.run().unwrap().is_configuring());
        assert_eq!(app.starting, None);
        assert_eq!(app.page, Page::Run(RunPage::Overview));
    }

    #[gpui_kit::test]
    fn a_restarted_file_waits_once_and_cancelling_keeps_the_old_run(cx: &mut TestAppContext) {
        let mut app = app(cx);
        let old = ended_run(&mut app, None);
        app.run_by_id_mut(old).unwrap().file = Some(ScriptFile::default());

        app.restart_run(old);
        let waiting = app.active_run.unwrap();
        assert_ne!(waiting, old);
        assert!(app.run().unwrap().is_configuring());

        app.go(Page::History, Some(old));
        app.restart_run(old);
        assert_eq!(app.active_run, Some(waiting));
        assert_eq!(app.runs.len(), 2);

        app.answer_form(waiting, crate::form::Outcome::Cancelled);
        assert_eq!(app.runs.len(), 1);
        assert_eq!(app.runs[0].id, old);
    }

    #[gpui_kit::test]
    fn starting_a_run_from_its_settings_opens_its_overview(cx: &mut TestAppContext) {
        let mut app = app(cx);
        let old = ended_run(&mut app, Some((180_000, 0, 0)));
        let spec = serde_json::json!({
            "fields": [{ "id": "ore", "type": "text", "label": "Ore", "default": "Iron" }]
        });
        app.restart_listed(old, listed(serde_json::json!({ "settings": spec })));
        let id = app.active_run.unwrap();
        assert_eq!(app.page, Page::Run(RunPage::Tools(ToolsTab::Settings)));
        app.run_by_id_mut(id).unwrap().source = None;

        app.answer_form(
            id,
            crate::form::Outcome::Submitted(serde_json::json!({ "ore": "Coal" })),
        );
        assert_eq!(app.page, Page::Run(RunPage::Overview));
        assert_eq!(app.active_run, Some(id));
    }

    #[gpui_kit::test]
    fn a_collapsed_output_stays_collapsed_across_pages_until_it_is_opened(cx: &mut TestAppContext) {
        let mut app = app(cx);
        let id = ended_run(&mut app, None);
        let visit = |app: &mut LoaderApp, page| {
            app.go(page, Some(id));
            app.follow_tab();
            app.log_collapsed
        };
        assert!(!visit(&mut app, Page::Run(RunPage::Overview)));
        assert!(visit(&mut app, Page::Inbox));
        assert!(!visit(&mut app, Page::Store(Section::Scripts)));

        app.collapse_log(true);
        assert!(visit(&mut app, Page::Run(RunPage::Overview)));
        assert!(visit(&mut app, Page::Inbox));
        assert!(visit(&mut app, Page::Store(Section::Scripts)));

        app.collapse_log(false);
        assert!(!visit(&mut app, Page::Run(RunPage::Overview)));
    }
}
