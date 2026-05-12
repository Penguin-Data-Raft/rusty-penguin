//! In-Memory State Store
//!
//! This module provides a backward-compatible alias for `FastMemoryStateStore`.
//! The underlying implementation uses DashMap for lock-free concurrent access.
//!
//! # Performance
//!
//! - **Reads**: ~20-30 nanoseconds (lock-free)
//! - **Writes**: ~40-60 nanoseconds (per-shard locking)
//!
//! # Usage
//!
//! ```rust,ignore
//! use penguin_catalog::state::MemoryStateStore;
//!
//! let store = MemoryStateStore::new();
//! ```

pub use super::fast_memory::FastMemoryStateStore as MemoryStateStore;
