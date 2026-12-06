//! looper-engine - the loop core plus the measuring tools it grew out of.
//!
//! The crate has two front ends and one body:
//!
//! * `src/main.rs` - the CLI (`list`, `thru`, `click`, `latency`, `soak`, `live`, `score`,
//!   `fxbench`, `calibrate`, `midi`). It is the measuring instrument and stays exactly as it was.
//! * `app/src-tauri` - the desktop app. It uses [`audio`] to open devices and [`engine`] to run
//!   the loop core, and puts a window in front of it instead of a keyboard.
//!
//! Real-time rule for everything below: no allocation, no locking, no logging, no formatting and
//! no file access inside an audio callback. Callbacks only touch atomics, pre-allocated buffers
//! and lock-free ring buffers.

pub mod audio;
pub mod capture;
pub mod click;
pub mod duplex;
pub mod engine;
pub mod fifo;
pub mod harmonizer;
pub mod latency;
pub mod load;
pub mod meter;
pub mod midi;
pub mod plugin;
pub mod render;
pub mod rt;
pub mod score;
pub mod soak;

/// The engine's own tests count allocations inside the audio path (`rt`, `engine::rt_tests`).
#[cfg(test)]
#[global_allocator]
static ALLOC: rt::CountingAlloc = rt::CountingAlloc;

use std::sync::mpsc::{Receiver, channel};

/// Non-blocking "press Enter to stop": a helper thread owns stdin, the main loop polls the
/// channel. Never touched from an audio callback.
pub fn wait_for_enter() -> Receiver<()> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        let _ = tx.send(());
    });
    rx
}
