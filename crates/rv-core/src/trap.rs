/// The reason the guest program stopped abnormally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trap {
    /// The instruction is not recognised.
    IllegalInstruction,
    /// A memory access fell outside the accessible range.
    MemoryFault,
}
