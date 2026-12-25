use std::{
    collections::VecDeque,
    sync::mpsc::Sender,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use super::runner::Message;
use crate::http::{Request, Response};

const MAX_WAITING: usize = 8;
const ANSWER_TIME: Duration = Duration::from_secs(5);
const UNANSWERED: &str = "no answer, is the loader open?";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginRequest {
    pub id: u64,
    pub plugin: String,
    pub request: Request,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub id: u64,
    pub answer: Result<Response, String>,
}

struct Waiting {
    asked: PluginRequest,
    number: u32,
    plugin: Sender<Message>,
}

impl Waiting {
    fn finish(self, answer: Result<Response, String>) {
        let _ = self.plugin.send(Message::Answer {
            number: self.number,
            answer,
        });
    }
}

pub struct Requests {
    next: u64,
    current: Option<(Waiting, Instant)>,
    waiting: VecDeque<Waiting>,
}

#[derive(Debug, PartialEq)]
pub enum Step {
    Nothing,
    Publish(PluginRequest),
    Clear,
}

impl Requests {
    pub fn new(first: u64) -> Self {
        Self {
            next: first,
            current: None,
            waiting: VecDeque::new(),
        }
    }

    pub fn ask(&mut self, name: &str, number: u32, request: Request, plugin: Sender<Message>) {
        let id = self.next;
        self.next += 1;
        let waiting = Waiting {
            asked: PluginRequest {
                id,
                plugin: name.to_owned(),
                request,
            },
            number,
            plugin,
        };
        if self.waiting.len() >= MAX_WAITING {
            waiting.finish(Err("too many requests at once".into()));
        } else {
            self.waiting.push_back(waiting);
        }
    }

    pub fn step(&mut self, now: Instant, answer: Option<Answer>) -> Step {
        let finished = match (&self.current, answer) {
            (Some((current, _)), Some(answer)) if current.asked.id == answer.id => {
                Some(answer.answer)
            }
            (Some((_, until)), _) if now >= *until => Some(Err(UNANSWERED.into())),
            _ => None,
        };
        let ended = finished.is_some();
        if let Some(answer) = finished
            && let Some((current, _)) = self.current.take()
        {
            current.finish(answer);
        }
        if self.current.is_none()
            && let Some(next) = self.waiting.pop_front()
        {
            let asked = next.asked.clone();
            let time = Duration::from_millis(asked.request.timeout_ms) + ANSWER_TIME;
            self.current = Some((next, now + time));
            return Step::Publish(asked);
        }
        if ended { Step::Clear } else { Step::Nothing }
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, sync::mpsc};

    use super::*;

    fn request() -> Request {
        crate::http::parse_request(r#"{"url":"https://example.com","timeout":1000}"#).unwrap()
    }

    fn response() -> Response {
        Response {
            status: 200,
            headers: BTreeMap::new(),
            body: "[]".into(),
        }
    }

    #[test]
    fn requests_go_out_one_at_a_time_and_each_gets_its_own_answer() {
        let (plugin, messages) = mpsc::channel();
        let now = Instant::now();
        let mut requests = Requests::new(40);
        assert_eq!(requests.step(now, None), Step::Nothing);
        requests.ask("a", 1, request(), plugin.clone());
        requests.ask("b", 2, request(), plugin);
        assert!(matches!(requests.step(now, None), Step::Publish(asked) if asked.id == 40));
        assert_eq!(requests.step(now, None), Step::Nothing);
        let answer = |id| {
            Some(Answer {
                id,
                answer: Ok(response()),
            })
        };
        assert_eq!(requests.step(now, answer(39)), Step::Nothing);
        assert!(messages.try_recv().is_err());
        assert!(matches!(requests.step(now, answer(40)), Step::Publish(asked) if asked.id == 41));
        assert!(matches!(
            messages.try_recv(),
            Ok(Message::Answer {
                number: 1,
                answer: Ok(_)
            })
        ));
        let late = now + Duration::from_secs(6);
        assert_eq!(requests.step(late, None), Step::Clear);
        assert!(matches!(
            messages.try_recv(),
            Ok(Message::Answer {
                number: 2,
                answer: Err(_)
            })
        ));
    }

    #[test]
    fn a_plugin_that_asks_too_much_is_told_so() {
        let (plugin, messages) = mpsc::channel();
        let mut requests = Requests::new(0);
        for number in 0..=MAX_WAITING as u32 {
            requests.ask("a", number, request(), plugin.clone());
        }
        assert!(matches!(
            messages.try_recv(),
            Ok(Message::Answer { number: 8, answer: Err(why) }) if why.contains("too many")
        ));
        assert!(messages.try_recv().is_err());
    }
}
