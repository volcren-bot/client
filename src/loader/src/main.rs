#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod account;
mod accounts;
mod agent_runs;
mod api;
mod app;
mod approval;
mod breaks;
mod counters;
mod earnings;
#[cfg(test)]
mod fake_api;
mod feedback;
#[cfg(test)]
mod flow_tests;
mod fold;
mod form;
mod highlight;
mod http;
mod icons;
mod injectors;
mod inventory;
mod layouts;
mod log_view;
mod logo;
mod loot;
mod mcp;
mod notifications;
mod packet_defs;
mod packets;
mod paths;
mod pipe;
mod plugin_web;
mod proxies;
mod queue;
mod queue_share;
mod script;
mod script_log;
mod script_names;
mod sdk;
mod session;
mod storage;
mod store;
mod terminal;
mod transports;
mod ui;
mod update;
mod vars;
mod wake;
mod whitelist;
mod widgets;
mod workspace;
mod xp;

pub const APP_ID: &str = "Loader";

fn main() {
    if std::env::args().nth(1).as_deref() == Some("mcp") {
        let _instance = update::Instance::hold();
        mcp::serve();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some(approval::COMMAND) {
        approval::serve();
        return;
    }
    #[cfg(windows)]
    if update::finish_if_asked() {
        return;
    }
    let instance = update::Instance::hold();
    if instance.alone() {
        update::cleanup();
    }
    transports::start();
    let storage = storage::Storage::open();
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            app::LoaderApp::open_window(cx, storage, instance);
        });
    #[cfg(not(windows))]
    update::relaunch_after_exit();
}
