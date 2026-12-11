use std::time::{Duration, Instant};

use super::{Event, LoaderApp, Log, LogTab, Tone, backend, loaded_in};

const POLL_EVERY: Duration = Duration::from_millis(500);

pub(super) struct AgentLog {
    pub(super) log: Log,
    next: u64,
    asked: Option<Instant>,
    pending: bool,
    error: Option<String>,
}

impl AgentLog {
    fn new(keep: usize, stamps: bool) -> Self {
        Self {
            log: Log::new(keep, stamps),
            next: 0,
            asked: None,
            pending: false,
            error: None,
        }
    }

    fn read(&mut self, result: Result<injector::AgentLogPage, String>) {
        self.pending = false;
        match result {
            Ok(page) => {
                self.error = None;
                if page.dropped > 0 {
                    self.log.push_tone(
                        Tone::Warning,
                        format!(
                            "{} agent lines were overwritten before they were read.",
                            page.dropped
                        ),
                    );
                }
                for line in page.lines {
                    self.log.push(false, line);
                }
                self.next = page.next;
            }
            Err(error) => {
                if self.error.as_ref() != Some(&error) {
                    self.log.push(true, error.clone());
                    self.error = Some(error);
                }
            }
        }
    }
}

impl LoaderApp {
    pub(super) fn context_client(&self) -> Option<u32> {
        self.page.client().or_else(|| {
            self.context_run()
                .and_then(|id| self.run_by_id(id))
                .and_then(|run| run.target.as_ref())
                .map(|target| target.client.pid)
        })
    }

    pub(super) fn shown_agent_client(&self) -> Option<u32> {
        self.context_client()
            .filter(|&pid| loaded_in(&self.targets, Some(pid)).is_some())
    }

    pub(super) fn agent_log_ref(&self, pid: u32) -> Option<&Log> {
        self.agent_logs.get(&pid).map(|agent| &agent.log)
    }

    pub(super) fn agent_log_mut(&mut self, pid: u32) -> &mut Log {
        let (keep, stamps) = (self.settings.log_lines, self.settings.log_timestamps);
        &mut self
            .agent_logs
            .entry(pid)
            .or_insert_with(|| AgentLog::new(keep, stamps))
            .log
    }

    pub(super) fn agent_logs_mut(&mut self) -> impl Iterator<Item = &mut Log> {
        self.agent_logs.values_mut().map(|agent| &mut agent.log)
    }

    pub(super) fn poll_agent_log(&mut self) {
        let LogTab::Agent(pid) = self.log_tab else {
            return;
        };
        let Some(target) = loaded_in(&self.targets, Some(pid)).cloned() else {
            return;
        };
        self.wake.wake_after(POLL_EVERY);
        self.agent_log_mut(pid);
        let Some(agent) = self.agent_logs.get_mut(&pid) else {
            return;
        };
        if agent.pending || agent.asked.is_some_and(|at| at.elapsed() < POLL_EVERY) {
            return;
        }
        agent.pending = true;
        agent.asked = Some(Instant::now());
        let since = agent.next;
        self.background(move |settings| Event::AgentLog {
            pid,
            result: backend::agent_log(&target, &settings, since),
        });
    }

    pub(super) fn agent_log_read(
        &mut self,
        pid: u32,
        result: Result<injector::AgentLogPage, String>,
    ) {
        if let Some(agent) = self.agent_logs.get_mut(&pid) {
            agent.read(result);
        }
    }

    pub(super) fn forget_agent_logs(&mut self) {
        let targets = &self.targets;
        self.agent_logs
            .retain(|pid, _| targets.iter().any(|t| t.client.pid == *pid));
    }
}
