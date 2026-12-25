use alloc::{format, string::String, vec::Vec};
use core::ptr::{addr_of, addr_of_mut, copy_nonoverlapping, read_volatile, write_volatile};

use crate::{
    state::{copy_bytes, seqlock_read_with, seqlock_write_with},
    Mapped,
};

const READ_ATTEMPTS: usize = 4;

#[repr(C)]
pub struct Block<const N: usize> {
    sequence: u32,
    writer: u32,
    len: u32,
    data: [u8; N],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetch {
    Same,
    Busy,
    Changed {
        sequence: u32,
        writer: u32,
        bytes: Vec<u8>,
    },
}

impl<const N: usize> Mapped<'_, Block<N>> {
    pub fn publish(self, writer: u32, bytes: &[u8]) -> Result<(), String> {
        if bytes.len() > N {
            return Err(format!("{} bytes don't fit in {N}", bytes.len()));
        }
        let this = self.as_ptr();
        unsafe {
            seqlock_write_with(addr_of_mut!((*this).sequence), this, |this| {
                copy_nonoverlapping(
                    bytes.as_ptr(),
                    addr_of_mut!((*this).data).cast::<u8>(),
                    bytes.len(),
                );
                write_volatile(addr_of_mut!((*this).len), bytes.len() as u32);
                write_volatile(addr_of_mut!((*this).writer), writer);
            });
        }
        Ok(())
    }

    pub fn sequence(self) -> u32 {
        unsafe { read_volatile(addr_of!((*self.as_ptr()).sequence)) }
    }

    pub fn fetch(self, seen: Option<u32>) -> Fetch {
        let sequence = self.sequence();
        if sequence.is_multiple_of(2) && Some(sequence) == seen {
            return Fetch::Same;
        }
        let this = self.as_ptr();
        let read = unsafe {
            seqlock_read_with(addr_of!((*this).sequence), READ_ATTEMPTS, || {
                let len = (read_volatile(addr_of!((*this).len)) as usize).min(N);
                let mut bytes = Vec::new();
                copy_bytes(addr_of!((*this).data).cast(), len, &mut bytes);
                (read_volatile(addr_of!((*this).writer)), bytes)
            })
        };
        match read {
            Some((sequence, _)) if Some(sequence) == seen => Fetch::Same,
            Some((sequence, (writer, bytes))) => Fetch::Changed {
                sequence,
                writer,
                bytes,
            },
            None => Fetch::Busy,
        }
    }
}
