#![allow(clippy::missing_safety_doc)]

macro_rules! agent_log {
    ($($arg:tt)*) => {
        $crate::client::agent_log::line("Agent", &format!($($arg)*))
    };
}

mod client;
mod shared;
