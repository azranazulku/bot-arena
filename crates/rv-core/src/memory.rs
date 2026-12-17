use crate::Trap;

/// Guest memory: 1 MiB, fixed size.
pub struct Memory {
    bytes: Vec<u8>,
}

impl Memory {
    /// Total size of guest memory in bytes (1 MiB).
    pub const SIZE: u32 = 0x0010_0000;
    /// Lowest accessible address; programs are loaded here.
    pub const PROGRAM_BASE: u32 = 0x0001_0000;
    /// Top of the stack, and the end (exclusive) of the accessible range.
    pub const STACK_TOP: u32 = 0x000F_FFF0;

    /// Creates zero-filled memory.
    pub fn new() -> Self {
        Self {
            bytes: vec![0; Self::SIZE as usize],
        }
    }

    /// Reads a little-endian 32-bit word.
    ///
    /// All four bytes must lie in `PROGRAM_BASE..STACK_TOP`.
    pub fn read_u32(&self, addr: u32) -> Result<u32, Trap> {
        let end = addr.checked_add(4).ok_or(Trap::MemoryFault)?;
        if addr < Self::PROGRAM_BASE || end > Self::STACK_TOP {
            return Err(Trap::MemoryFault);
        }
        let word = self
            .bytes
            .get(addr as usize..end as usize)
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or(Trap::MemoryFault)?;
        Ok(u32::from_le_bytes(word))
    }

    /// Places a word directly into the backing storage, for test setup only.
    #[cfg(test)]
    pub(crate) fn put_u32(&mut self, addr: u32, value: u32) {
        let start = addr as usize;
        self.bytes[start..start + 4].copy_from_slice(&value.to_le_bytes());
    }
}

impl Default for Memory {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_words_as_little_endian() {
        let mut mem = Memory::new();
        mem.bytes[0x10000..0x10004].copy_from_slice(&[0x78, 0x56, 0x34, 0x12]);
        assert_eq!(mem.read_u32(0x10000), Ok(0x1234_5678));
    }

    #[test]
    fn range_boundaries_are_enforced() {
        let mem = Memory::new();
        assert_eq!(mem.read_u32(Memory::PROGRAM_BASE), Ok(0));
        assert_eq!(mem.read_u32(Memory::STACK_TOP - 4), Ok(0));

        for addr in [
            0,
            Memory::PROGRAM_BASE - 1,
            Memory::STACK_TOP - 3, // last byte falls outside
            Memory::STACK_TOP,
            Memory::SIZE,
            u32::MAX, // addr + 4 overflows
        ] {
            assert_eq!(mem.read_u32(addr), Err(Trap::MemoryFault), "{addr:#x}");
        }
    }
}
