//! Deterministic synthetic CSV fixtures for Rowray, with manifests of the expected answers.
//!
//! Every generator is a pure function of its options and seed: the same inputs always give
//! byte-identical files. See `tools/fixtures/README.md`.

pub mod all;
pub mod compare;
pub mod csvw;
pub mod health;
pub mod manifest;
pub mod numbers;
pub mod pools;
pub mod rng;
pub mod row;
pub mod size;
pub mod transactions;
pub mod variants;

/// Default seed for every generator.
pub const DEFAULT_SEED: u64 = 42;
