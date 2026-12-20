//! Local CPU speech synthesis. The caller runs the model in a disposable child.
//! Adapted from the Supertonic Node.js reference, copyright (c) 2025 Supertone Inc. (MIT).
mod settings;
mod plan;
mod text;
mod inference;
mod pipe;
pub mod model;
pub use settings::{Custom,Embedding,Settings,Profile,VOICES,PRESETS};
pub use plan::{Part,Quotes};
pub use text::{Request,language};
pub use pipe::{Session,Stop,serve};

pub const RATE:usize=44100;

#[cfg(test)]
mod tests;
