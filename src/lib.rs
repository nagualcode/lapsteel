#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]
pub mod denormals;
pub mod dsp;
pub mod params;
/// Seeds every string's own small differences.
pub const SERIAL: u32 = 1932;
