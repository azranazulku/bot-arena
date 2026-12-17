/// The general-purpose registers x0 to x31, in order, by their standard ABI names.
///
/// For ECALL, the call number is in `A7`, the arguments start at `A0`, and the result
/// is returned in `A0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reg {
    /// Always reads as zero; writes are discarded.
    Zero = 0,
    Ra,
    Sp,
    Gp,
    Tp,
    T0,
    T1,
    T2,
    S0,
    S1,
    A0,
    A1,
    A2,
    A3,
    A4,
    A5,
    A6,
    A7,
    S2,
    S3,
    S4,
    S5,
    S6,
    S7,
    S8,
    S9,
    S10,
    S11,
    T3,
    T4,
    T5,
    T6,
}
