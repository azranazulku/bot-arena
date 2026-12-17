use std::ops::Range;

use crate::Trap;

/// Guest memory: 1 MiB, fixed size, little-endian.
///
/// Every byte of an access must lie in `PROGRAM_BASE..STACK_TOP`. The address of an 8,
/// 16 or 32-bit access must also be a multiple of its size. Anything else returns a
/// [`Trap`].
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

    pub fn read_u8(&self, addr: u32) -> Result<u8, Trap> {
        self.read(addr).map(u8::from_le_bytes)
    }

    pub fn read_u16(&self, addr: u32) -> Result<u16, Trap> {
        self.read(addr).map(u16::from_le_bytes)
    }

    pub fn read_u32(&self, addr: u32) -> Result<u32, Trap> {
        self.read(addr).map(u32::from_le_bytes)
    }

    pub fn write_u8(&mut self, addr: u32, value: u8) -> Result<(), Trap> {
        self.write(addr, value.to_le_bytes())
    }

    pub fn write_u16(&mut self, addr: u32, value: u16) -> Result<(), Trap> {
        self.write(addr, value.to_le_bytes())
    }

    pub fn write_u32(&mut self, addr: u32, value: u32) -> Result<(), Trap> {
        self.write(addr, value.to_le_bytes())
    }

    /// Returns `len` bytes of memory. `addr` needs no alignment.
    ///
    /// An empty read touches no memory, so it succeeds at any address.
    pub fn read_bytes(&self, addr: u32, len: u32) -> Result<&[u8], Trap> {
        if len == 0 {
            return Ok(&[]);
        }
        self.bytes
            .get(Self::range(addr, len)?)
            .ok_or(Trap::MemoryFault)
    }

    /// Copies `data` into memory. `addr` needs no alignment.
    ///
    /// Either all of `data` is written or, on a trap, none of it. An empty write touches
    /// no memory, so it succeeds at any address.
    pub fn write_bytes(&mut self, addr: u32, data: &[u8]) -> Result<(), Trap> {
        if data.is_empty() {
            return Ok(());
        }
        let len = u32::try_from(data.len()).map_err(|_| Trap::MemoryFault)?;
        self.bytes
            .get_mut(Self::range(addr, len)?)
            .ok_or(Trap::MemoryFault)?
            .copy_from_slice(data);
        Ok(())
    }

    fn read<const N: usize>(&self, addr: u32) -> Result<[u8; N], Trap> {
        self.bytes
            .get(Self::checked_range::<N>(addr)?)
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or(Trap::MemoryFault)
    }

    fn write<const N: usize>(&mut self, addr: u32, value: [u8; N]) -> Result<(), Trap> {
        self.bytes
            .get_mut(Self::checked_range::<N>(addr)?)
            .ok_or(Trap::MemoryFault)?
            .copy_from_slice(&value);
        Ok(())
    }

    /// Validates an `N`-byte access and returns its index range.
    ///
    /// An access that is both out of range and misaligned is a `MemoryFault`.
    fn checked_range<const N: usize>(addr: u32) -> Result<Range<usize>, Trap> {
        let size = N as u32;
        let range = Self::range(addr, size)?;
        if !addr.is_multiple_of(size) {
            return Err(Trap::MisalignedAccess);
        }
        Ok(range)
    }

    /// Returns the index range of `addr..addr + len` if all of it is accessible.
    pub(crate) fn range(addr: u32, len: u32) -> Result<Range<usize>, Trap> {
        let end = addr.checked_add(len).ok_or(Trap::MemoryFault)?;
        if addr < Self::PROGRAM_BASE || end > Self::STACK_TOP {
            return Err(Trap::MemoryFault);
        }
        Ok(addr as usize..end as usize)
    }
}

impl Default for Memory {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn reads_are_little_endian() {
        let mut mem = Memory::new();
        mem.bytes[0x10000..0x10004].copy_from_slice(&[0x78, 0x56, 0x34, 0x12]);
        assert_eq!(mem.read_u8(0x10000), Ok(0x78));
        assert_eq!(mem.read_u16(0x10000), Ok(0x5678));
        assert_eq!(mem.read_u16(0x10002), Ok(0x1234));
        assert_eq!(mem.read_u32(0x10000), Ok(0x1234_5678));
    }

    #[test]
    fn writes_are_little_endian() {
        let mut mem = Memory::new();
        assert_eq!(mem.write_u32(0x10000, 0x1234_5678), Ok(()));
        assert_eq!(mem.write_u16(0x10004, 0xABCD), Ok(()));
        assert_eq!(mem.write_u8(0x10006, 0xEF), Ok(()));
        assert_eq!(
            mem.bytes[0x10000..0x10008],
            [0x78, 0x56, 0x34, 0x12, 0xCD, 0xAB, 0xEF, 0x00]
        );
    }

    #[test]
    fn range_boundaries_are_accessible() {
        let mut mem = Memory::new();
        for addr in [Memory::PROGRAM_BASE, Memory::STACK_TOP - 4] {
            assert_eq!(mem.write_u32(addr, 1), Ok(()));
            assert_eq!(mem.read_u32(addr), Ok(1));
        }
        assert_eq!(mem.write_u16(Memory::STACK_TOP - 2, 2), Ok(()));
        assert_eq!(mem.read_u16(Memory::STACK_TOP - 2), Ok(2));
        assert_eq!(mem.write_u8(Memory::STACK_TOP - 1, 3), Ok(()));
        assert_eq!(mem.read_u8(Memory::STACK_TOP - 1), Ok(3));
    }

    #[test]
    fn accesses_outside_the_range_fault() {
        let mut mem = Memory::new();
        for addr in [
            0,
            Memory::PROGRAM_BASE - 4,
            Memory::STACK_TOP,
            Memory::SIZE,
            u32::MAX - 3, // addr + 4 overflows
        ] {
            let fault = Trap::MemoryFault;
            assert_eq!(mem.read_u8(addr), Err(fault), "{addr:#x}");
            assert_eq!(mem.read_u16(addr), Err(fault), "{addr:#x}");
            assert_eq!(mem.read_u32(addr), Err(fault), "{addr:#x}");
            assert_eq!(mem.write_u8(addr, 1), Err(fault), "{addr:#x}");
            assert_eq!(mem.write_u16(addr, 1), Err(fault), "{addr:#x}");
            assert_eq!(mem.write_u32(addr, 1), Err(fault), "{addr:#x}");
        }
        assert_eq!(mem.read_u8(u32::MAX), Err(Trap::MemoryFault));
        assert!(mem.bytes.iter().all(|&byte| byte == 0));
    }

    #[test]
    fn write_bytes_copies_all_or_nothing() {
        let mut mem = Memory::new();
        assert_eq!(mem.write_bytes(0x10001, &[1, 2, 3]), Ok(()));
        assert_eq!(mem.bytes[0x10000..0x10005], [0, 1, 2, 3, 0]);

        let last = Memory::STACK_TOP - 2;
        assert_eq!(mem.write_bytes(last, &[4, 5]), Ok(()));
        for addr in [last + 1, Memory::PROGRAM_BASE - 1, u32::MAX] {
            assert_eq!(mem.write_bytes(addr, &[9, 9]), Err(Trap::MemoryFault));
        }
        assert!(!mem.bytes.contains(&9));
        assert_eq!(mem.write_bytes(0, &[]), Ok(()));
    }

    #[test]
    fn read_bytes_checks_the_whole_range() {
        let mut mem = Memory::new();
        mem.write_bytes(0x10001, &[1, 2, 3]).unwrap();
        assert_eq!(mem.read_bytes(0x10000, 5), Ok(&[0, 1, 2, 3, 0][..]));

        let accessible = Memory::STACK_TOP - Memory::PROGRAM_BASE;
        assert!(mem.read_bytes(Memory::PROGRAM_BASE, accessible).is_ok());
        for (addr, len) in [
            (Memory::PROGRAM_BASE, accessible + 1),
            (Memory::PROGRAM_BASE - 1, 2),
            (Memory::STACK_TOP, 1),
            (0x10000, u32::MAX), // addr + len overflows
        ] {
            assert_eq!(mem.read_bytes(addr, len), Err(Trap::MemoryFault));
        }
        assert_eq!(mem.read_bytes(0, 0), Ok(&[][..]));
    }

    #[test]
    fn out_of_range_takes_priority_over_misalignment() {
        let mem = Memory::new();
        assert_eq!(mem.read_u32(Memory::STACK_TOP - 3), Err(Trap::MemoryFault));
        assert_eq!(
            mem.read_u32(Memory::PROGRAM_BASE - 1),
            Err(Trap::MemoryFault)
        );
        assert_eq!(mem.read_u16(u32::MAX), Err(Trap::MemoryFault));
    }

    #[test]
    fn misaligned_accesses_trap() {
        let mut mem = Memory::new();
        for addr in [0x10001, 0x10003] {
            assert_eq!(mem.read_u16(addr), Err(Trap::MisalignedAccess));
            assert_eq!(mem.write_u16(addr, 1), Err(Trap::MisalignedAccess));
        }
        for addr in [0x10001, 0x10002, 0x10003] {
            assert_eq!(mem.read_u32(addr), Err(Trap::MisalignedAccess));
            assert_eq!(mem.write_u32(addr, 1), Err(Trap::MisalignedAccess));
        }
        assert!(mem.bytes.iter().all(|&byte| byte == 0));
    }
}
