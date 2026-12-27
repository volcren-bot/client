use alloc::{format, string::String};
use core::ptr::addr_of_mut;

use crate::{block::Block, Mapped, PROTOCOL_VERSION};

pub fn mapping_name(pid: u32) -> String {
    format!("AGENT_WORLD_{pid}_{PROTOCOL_VERSION}")
}

pub const VIEW: usize = 0;
pub const SCRIPT: usize = 1;
pub const PLUGINS: usize = 2;
pub const INSPECTOR: usize = 3;
pub const CHANNELS: usize = 4;
const CHANNEL_BYTES: usize = 1 << 20;
const FONT_BYTES: usize = 1 << 17;

pub type Channel = Block<CHANNEL_BYTES>;
pub type Font = Block<FONT_BYTES>;

#[repr(C)]
pub struct World {
    font: Font,
    channels: [Channel; CHANNELS],
}

pub const SIZE: usize = size_of::<World>();

impl<'a> Mapped<'a, World> {
    pub fn font(self) -> Mapped<'a, Font> {
        unsafe { self.part(addr_of_mut!((*self.as_ptr()).font)) }
    }

    pub fn channel(self, channel: usize) -> Option<Mapped<'a, Channel>> {
        (channel < CHANNELS)
            .then(|| unsafe { self.part(addr_of_mut!((*self.as_ptr()).channels[channel])) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{block::Fetch, ring::Zeroed};
    use alloc::vec;

    #[test]
    fn a_published_channel_reads_back_once() {
        let memory = Zeroed::<World>::new();
        let channel = memory.mapped().channel(SCRIPT).unwrap();
        assert!(
            matches!(channel.fetch(None), Fetch::Changed { ref bytes, .. } if bytes.is_empty())
        );
        channel.publish(42, &[1, 2, 3]).unwrap();
        let Fetch::Changed {
            sequence,
            writer,
            bytes,
        } = channel.fetch(None)
        else {
            panic!("expected a change");
        };
        assert_eq!((writer, bytes), (42, vec![1, 2, 3]));
        assert_eq!(channel.fetch(Some(sequence)), Fetch::Same);
    }

    #[test]
    fn too_many_bytes_are_refused_and_leave_the_channel_alone() {
        let memory = Zeroed::<World>::new();
        let world = memory.mapped();
        let font = world.font();
        font.publish(1, &[9]).unwrap();
        let before = font.sequence();
        assert!(font.publish(1, &vec![0; FONT_BYTES + 1]).is_err());
        assert_eq!(font.sequence(), before);
        assert!(world.channel(CHANNELS).is_none());
    }

    #[test]
    fn the_mapping_name_carries_the_protocol() {
        assert_eq!(mapping_name(7), format!("AGENT_WORLD_7_{PROTOCOL_VERSION}"));
    }
}
