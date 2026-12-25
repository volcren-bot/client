#[cfg_attr(not(windows), allow(dead_code))]
mod bundled;
pub mod data;
#[cfg(windows)]
mod host;
#[cfg_attr(not(windows), allow(dead_code))]
mod icon;
#[cfg_attr(not(windows), allow(dead_code))]
mod package;
#[cfg_attr(not(windows), allow(dead_code))]
mod runner;

pub use bundled::{Plugin, State};
#[cfg(windows)]
pub use host::{bundled, ensure, folder, host, install, uninstall};
