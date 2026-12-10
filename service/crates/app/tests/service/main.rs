//! The service's tests, against a real Postgres.
//!
//! Every test drives the whole program through its routes, as a client would, with the
//! outside world replaced at its seams: mail is recorded, stores are in memory, and nothing
//! leaves the machine. When no Postgres answers, each test says so and passes without
//! running.

mod harness;

mod accounts;
mod base;
mod catalog;
mod collection;
mod compat;
mod consented;
mod events;
mod image;
mod isolation;
mod lists;
mod load;
mod market;
mod mcp;
mod metagame;
mod models;
mod moderation;
mod notifications;
mod overlays;
mod play;
mod search;
mod social;
mod store;
mod sync;
mod telemetry;
mod trading;
