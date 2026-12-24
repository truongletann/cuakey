//! Telex engine của `cua`: thuần logic, không phụ thuộc hệ điều hành.
//!
//! Tầng app gọi [`Engine::press`] / [`Engine::backspace`] / [`Engine::escape`] cho mỗi phím
//! và thực hiện [`Action`] trả về (xóa bao nhiêu ký tự, gõ chuỗi gì, có cho phím gốc đi không).

mod chars;
mod config;
mod context;
mod engine;
mod learning;
mod lexicon;
mod syllable;
mod word;

#[cfg(test)]
mod lexicon_gen;
#[cfg(test)]
mod p0_audit;

pub use config::Config;
pub use context::BoundaryKind;
pub use engine::{Action, Engine};
