//! Plays a made-up session into a log file, a part at a time, for trying the companion
//! without a game client.
//!
//! ```sh
//! cargo run -p riffle-companion --example write_log -- <path of the log> [seconds between parts]
//! ```
//!
//! The session is the one the tests of the pages are shown.

#[path = "../tests/support/mod.rs"]
mod support;

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::thread;
use std::time::Duration;

fn main() {
    let mut arguments = std::env::args().skip(1);
    let path = arguments.next().expect("the path of the log to write");
    let wait = arguments
        .next()
        .map_or(1, |seconds| seconds.parse().expect("whole seconds"));
    if let Some(folder) = Path::new(&path).parent() {
        fs::create_dir_all(folder).expect("the log's folder is made");
    }
    fs::write(&path, "").expect("the log is begun");
    for part in support::session() {
        let mut log = OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("the log opens");
        log.write_all(part.as_bytes()).expect("the log is written");
        println!("wrote {} bytes", part.len());
        thread::sleep(Duration::from_secs(wait));
    }
}
