//! Readers for the files game clients write.
//!
//! Each reader takes a file's bytes and gives the person's own games as plain data. A
//! reader owns nothing and reaches nothing: it does not find the file, watch it, or send
//! what it read anywhere. It never fails on a file it does not understand; what it could
//! not read is counted in the result.
//!
//! A reader lives under its game, since a client's log is that game's own format.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod mtg;
