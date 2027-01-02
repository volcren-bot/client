use std::sync::OnceLock;

use retour::{Function, GenericDetour};

pub unsafe fn function<T: Function>(address: u64) -> T {
    T::from_ptr(address as *const ())
}

pub struct Hook<T: Function, R = ()> {
    name: &'static str,
    created: OnceLock<(GenericDetour<T>, R)>,
}

impl<T: Function, R> Hook<T, R> {
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            created: OnceLock::new(),
        }
    }

    pub fn get(&self) -> Option<&(GenericDetour<T>, R)> {
        self.created.get()
    }

    pub fn original(&self) -> &GenericDetour<T> {
        &self.get().unwrap().0
    }

    pub fn is_enabled(&self) -> bool {
        self.get().is_some_and(|(detour, _)| detour.is_enabled())
    }

    pub unsafe fn create(&self, address: u64, detour: T) -> Option<GenericDetour<T>> {
        GenericDetour::new(function::<T>(address), detour)
            .map_err(|error| agent_log!("{} not hooked: {error}.", self.name))
            .ok()
    }

    pub unsafe fn enable(&self, created: GenericDetour<T>, rule: R) {
        let (detour, _) = self.created.get_or_init(|| (created, rule));
        match detour.enable() {
            Ok(()) => agent_log!("{} hooked.", self.name),
            Err(error) => agent_log!("{} not hooked: {error}.", self.name),
        }
    }

    pub unsafe fn install(&self, address: u64, detour: T, rule: R) -> bool {
        if self.get().is_none() {
            if let Some(created) = self.create(address, detour) {
                self.enable(created, rule);
            }
        }
        self.is_enabled()
    }

    pub unsafe fn disable(&self) {
        let Some((detour, _)) = self.get().filter(|_| self.is_enabled()) else {
            return;
        };
        match detour.disable() {
            Ok(()) => agent_log!("{} unhooked.", self.name),
            Err(error) => agent_log!("{} not unhooked: {error}.", self.name),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::hint::black_box;

    use super::*;

    type Add = unsafe extern "system" fn(u64, u64) -> u64;

    static ADD: Hook<Add, u64> = Hook::new("Test add");

    #[inline(never)]
    unsafe extern "system" fn add(a: u64, b: u64) -> u64 {
        black_box(black_box(a) + black_box(b))
    }

    unsafe extern "system" fn add_more(a: u64, b: u64) -> u64 {
        let (original, more) = ADD.get().unwrap();
        original.call(a, b) + more
    }

    #[test]
    fn a_hook_runs_until_it_is_disabled() {
        let target: Add = black_box(add);
        unsafe {
            assert!(!ADD.is_enabled());
            assert!(ADD.install(target as usize as u64, add_more, 10));
            assert_eq!(target(1, 2), 13);
            assert_eq!(ADD.original().call(1, 2), 3);
            assert!(ADD.install(target as usize as u64, add_more, 20));
            assert_eq!(target(1, 2), 13);
            ADD.disable();
            assert!(!ADD.is_enabled());
            assert_eq!(target(1, 2), 3);
        }
    }
}
