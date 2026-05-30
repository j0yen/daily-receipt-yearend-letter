//! yearend-letter — year-end thermal strip for the daily-receipt ritual.
//!
//! This library crate exposes the composable building blocks for the
//! `yearend-letter` CLI:
//!
//! - [`intake`] — cadence record loading and stub generation.
//! - [`prompt`] — Anthropic API prompt assembly with prompt caching.
//! - [`api`] — synchronous Anthropic messages API client.
//! - [`validate`] — parse and validate the returned letter text.
//! - [`render_strip`] — render a valid letter to ESC/POS bytes.
//! - [`render_png`] — rasterize a valid letter to a 400px-wide PNG.

#![deny(unsafe_code)]
#![deny(missing_docs)]
#![deny(unused_must_use)]
#![warn(unreachable_pub)]

pub mod api;
pub mod intake;
pub mod prompt;
pub mod render_png;
pub mod render_strip;
pub mod validate;
