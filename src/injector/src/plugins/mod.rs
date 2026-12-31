#[cfg(windows)]
mod account;
#[cfg_attr(not(windows), allow(dead_code))]
mod action;
#[cfg_attr(not(windows), allow(dead_code))]
mod bundled;
mod consent;
pub mod data;
#[cfg(windows)]
mod highlights;
#[cfg(windows)]
mod host;
#[cfg_attr(not(windows), allow(dead_code))]
mod icon;
#[cfg_attr(not(windows), allow(dead_code))]
mod package;
#[cfg_attr(not(windows), allow(dead_code))]
mod runner;
#[cfg_attr(not(windows), allow(dead_code))]
mod web;

pub use action::SOLVE_PUZZLE;
pub use bundled::{Plugin, State};
#[cfg(windows)]
pub use host::{answer, bundled, ensure, folder, host, install, request, uninstall};
pub use web::PluginRequest;
