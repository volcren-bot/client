use retour::{Function, GenericDetour};

pub unsafe fn function<T: Function>(address: u64) -> T {
    T::from_ptr(address as *const ())
}

pub unsafe fn create<T: Function>(address: u64, detour: T, what: &str) -> Option<GenericDetour<T>> {
    GenericDetour::new(function::<T>(address), detour)
        .map_err(|error| agent_log!("Failed to hook the {what}: {error}."))
        .ok()
}

pub unsafe fn enable<T: Function>(detour: &GenericDetour<T>, hook: &str, done: &str) {
    match detour.enable() {
        Ok(()) => agent_log!("{done}."),
        Err(error) => agent_log!("Failed to enable the {hook}: {error}."),
    }
}

pub unsafe fn enable_both<A: Function, B: Function>(
    first: &GenericDetour<A>,
    second: &GenericDetour<B>,
    hooks: &str,
    done: &str,
) {
    match (first.enable(), second.enable()) {
        (Ok(()), Ok(())) => agent_log!("{done}."),
        (first, second) => agent_log!(
            "Failed to enable the {hooks} hooks: {:?} {:?}.",
            first.err(),
            second.err()
        ),
    }
}

pub unsafe fn disable<T: Function>(
    detour: Option<&GenericDetour<T>>,
    hook: &str,
    done: Option<&str>,
) {
    let Some(detour) = detour.filter(|detour| detour.is_enabled()) else {
        return;
    };
    match (detour.disable(), done) {
        (Ok(()), Some(done)) => agent_log!("{done}."),
        (Ok(()), None) => {}
        (Err(error), _) => agent_log!("Failed to disable the {hook}: {error}."),
    }
}
