use std::sync::{Arc, Mutex, OnceLock};

use ipc::state::{state_memory_name, Layout, LayoutMemory, Shared};

use crate::shared::mapping::SharedMemory;

pub struct Mapping(SharedMemory<LayoutMemory>);

impl Mapping {
    fn create(pid: u32) -> Option<Self> {
        let memory = SharedMemory::create(&state_memory_name(pid)).ok()?;
        unsafe { Shared::create(memory.view()) };
        Some(Self(memory))
    }

    pub fn shared(&self) -> Shared<'_> {
        unsafe { Shared::attach(self.0.view()) }
    }
}

pub struct LayoutMap {
    mapping: Mutex<Option<Arc<Mapping>>>,
}

impl LayoutMap {
    pub fn create(pid: u32) -> Option<Self> {
        Some(Self {
            mapping: Mutex::new(Some(Arc::new(Mapping::create(pid)?))),
        })
    }

    pub fn publish(&self, layout: &Layout) {
        if let Some(mapping) = self.memory() {
            mapping.shared().write(layout);
        }
    }

    pub fn memory(&self) -> Option<Arc<Mapping>> {
        self.mapping
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn close(&self) {
        self.mapping
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
    }
}

pub static LAYOUT_MAP: OnceLock<LayoutMap> = OnceLock::new();

pub fn mapping() -> Option<Arc<Mapping>> {
    LAYOUT_MAP.get().and_then(|map| map.memory())
}
