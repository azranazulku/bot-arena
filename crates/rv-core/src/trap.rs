/// The reason the guest program stopped abnormally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trap {
    /// The instruction is not recognised.
    IllegalInstruction,
    /// A memory access fell outside the accessible range.
    MemoryFault,
    /// A jump or taken branch targets an address that is not a multiple of 4.
    MisalignedFetch,
}
