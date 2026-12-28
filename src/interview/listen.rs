//! Sound as the interview has it. Where it comes from: see `ear`.

/// Samples a second, in mono.
pub const RATE: f64 = 48000.0;

/// What a practice hands over.
pub enum Sound {
    Samples(Vec<f32>),
    /// It can't go on; why.
    Stopped(String),
}
