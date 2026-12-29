//! The privacy notice and the terms, and nothing else: what is here is what the
//! person reads and agrees to, letter by letter. See `notice` for what follows from a
//! change.
//!
//! These are placeholders. The real ones come from a lawyer; don't write any here, and
//! don't bring in a draft: this repo is public. As long as there is one 【待填】 in any of
//! the four, no build sends anything.

use super::{Text, Texts};

pub const REAL: Texts = Texts {
    privacy: Text { zh: "【待填】隱私權告知", en: "【待填】Privacy notice" },
    terms: Text { zh: "【待填】服務條款", en: "【待填】Terms" },
};

/// Of no meaning whatsoever, and as long as real ones may be: for tests and builds
/// with debug assertions.
#[cfg(any(test, debug_assertions))]
pub const MADE_UP: Texts = Texts {
    privacy: Text { zh: include_str!("made_up/privacy.zh.txt"), en: include_str!("made_up/privacy.en.txt") },
    terms: Text { zh: include_str!("made_up/terms.zh.txt"), en: include_str!("made_up/terms.en.txt") },
};
