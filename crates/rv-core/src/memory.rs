use std::ops::Range;

use crate::Trap;

/// Guest memory: 1 MiB, fixed size, little-endian.
///
/// Every byte of an access must lie in `PROGRAM_BASE..STACK_TOP`, and the address
/// must be a multiple of the access size; anything else returns a [`Trap`].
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
        let end = addr.checked_add(size).ok_or(Trap::MemoryFault)?;
        if addr < Self::PROGRAM_BASE || end > Self::STACK_TOP {
            return Err(Trap::MemoryFault);
        }
        if !addr.is_multiple_of(size) {
            return Err(Trap::MisalignedAccess);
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
