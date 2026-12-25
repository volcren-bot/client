pub mod data;
#[cfg(windows)]
mod host;
#[cfg_attr(not(windows), allow(dead_code))]
mod icon;
#[cfg_attr(not(windows), allow(dead_code))]
mod package;
#[cfg_attr(not(windows), allow(dead_code))]
mod runner;

#[cfg(windows)]
pub use host::{ensure, host};
