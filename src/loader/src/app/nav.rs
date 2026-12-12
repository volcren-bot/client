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
        if run.is_some() {
            self.active_run = run;
        }
        self.sidebar_open = false;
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
        self.go(Page::Client(pid), None);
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
            | Page::Store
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
        let mut parked = std::mem::replace(&mut self.dev, next);
        if let Some(tiles) = parked.tiles.take() {
            tiles.finish();
        }
        if let Some(old) = parked.pid {
            self.parked_dev.insert(old, parked);
        }
    }

    pub(super) fn forget_gone_clients(&mut self) {
        let listed = self.listed_clients();
        self.parked_dev.retain(|pid, _| listed.contains(pid));
        if self.dev.pid.is_some_and(|pid| !listed.contains(&pid)) {
            if let Some(tiles) = self.dev.tiles.take() {
                tiles.finish();
            }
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
}
