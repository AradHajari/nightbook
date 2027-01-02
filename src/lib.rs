//! Vixi Memory: one memory, shared across your AI providers and devices. Start with docs/DESIGN.md.

pub mod agents;
pub mod api;
pub mod app;
pub mod asker;
pub mod browser;
pub mod card;
pub mod client;
pub mod cuts;
pub mod float;
pub mod former;
pub mod home;
pub mod login;
pub mod mcp;
pub mod model;
pub mod project;
pub mod reader;
pub mod recall;
pub mod record;
pub mod redact;
pub mod server;
pub mod share;
pub mod sources;
pub mod store;
pub mod text;
pub mod topics;

#[cfg(test)]
mod random_tests;
