use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError},
    },
    time::Duration,
};

use decode::plugins::{ButtonStyle, Item};

use super::{
    package::Package,
    runner::{Message, Output, line, wrapped},
};

const LINE_LETTERS: usize = 34;
const CHECK: Duration = Duration::from_millis(600);

#[derive(Debug, Clone, Default)]
pub struct Consent {
    pub text: String,
    pub file: PathBuf,
}

impl Consent {
    pub fn new(text: String, data: &Path, id: &str) -> Self {
        Self {
            text,
            file: data.join(format!("{id}.consent")),
        }
    }

    fn given(&self) -> bool {
        fs::read_to_string(&self.file).is_ok_and(|agreed| agreed == self.text)
    }

    fn give(&self) -> std::io::Result<()> {
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(&self.file, &self.text)
    }

    fn question(&self, name: &str) -> Vec<Item> {
        vec![Item::Modal {
            title: name.to_owned(),
            lines: self
                .text
                .split('\n')
                .flat_map(|paragraph| wrapped(paragraph, LINE_LETTERS))
                .collect(),
            no: "No".into(),
            yes: "Yes".into(),
        }]
    }
}

fn refused() -> Vec<Item> {
    vec![
        line("This plugin is off, because you said", None),
        line("no to its question.", None),
        Item::Button {
            text: "Ask me again".into(),
            style: ButtonStyle::Normal,
        },
    ]
}

pub struct Agreed {
    pub shown: bool,
    pub number: u32,
}

pub fn wait(
    package: &Package,
    messages: &Receiver<Message>,
    stop: &AtomicBool,
    output: &dyn Output,
) -> Option<Agreed> {
    let (mut shown, mut number) = (false, 0);
    let Some(consent) = &package.consent else {
        return Some(Agreed { shown, number });
    };
    let mut asking = true;
    while !consent.given() {
        let message = match messages.recv_timeout(CHECK) {
            Ok(message) => message,
            Err(RecvTimeoutError::Timeout) if !stop.load(Ordering::Relaxed) => continue,
            Err(_) => return None,
        };
        match message {
            Message::Show(on) => shown = on,
            Message::Press { drawing, value, .. } if drawing == number => {
                if asking && value == 1 {
                    if let Err(error) = consent.give() {
                        output.log(&format!("The answer can't be saved: {error}"));
                    }
                    break;
                }
                asking = !asking;
            }
            Message::Press { .. } | Message::Answer { .. } => continue,
        }
        if shown {
            number += 1;
            let items = if asking {
                consent.question(&package.name)
            } else {
                refused()
            };
            output.draw(number, &items);
        }
    }
    Some(Agreed { shown, number })
}
