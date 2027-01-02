pub const USER_AGENT: &str = concat!("volcren-loader/", env!("VOLCREN_VERSION"));

pub fn project_dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("com", "volcren", "Volcren")
}
