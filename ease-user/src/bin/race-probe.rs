//! Test case - one thread reads a file while another closes its descriptor.
//!
//! The kernel test creates `RACEFILE.TXT` in the root (700 bytes, the byte at
//! offset `i` is `pattern(i)`), starts this program, and then starts a second
//! thread in the same process at the same entry point. Both threads run
//! `main`; the first to arrive is the reader and the second the closer.
//!
//! Each round the reader opens the file and reads it in a loop, and the
//! closer closes that descriptor underneath it, after a delay that changes
//! from round to round so that the close lands at different points in a
//! READ. The two threads share the descriptor table, so the reader's next
//! READ is refused, which ends its round.
//!
//! What must hold, however the two interleave:
//! - a READ either returns the right bytes for its offset or is refused with
//!   the bad-descriptor error, never anything else;
//! - every close succeeds: one open, one close;
//! - the kernel does not panic, and the file is closed afterwards (the
//!   kernel test checks that by opening it for write).
//!
//! Only the reader prints, once the closer has finished, so that lines from
//! two threads cannot run into each other. `RACE reads` is how many READs
//! returned data over the whole run: it varies, and is there to show that
//! reads really were in flight around the closes.
//!
//! The descriptor is shared between the threads as a number, which is the
//! other thing `Fd::from_raw` is for: `Fd` itself cannot be copied.

#![no_std]
#![no_main]

use core::hint::spin_loop;
use core::mem::ManuallyDrop;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use ease_ulib::{Fd, FileAccess, STDIN, close, open, println, read};

const FILE: &str = "RACEFILE.TXT";

/// Open, read and close rounds
const ROUNDS: usize = 200;

/// The descriptor every round's open gets: the table gives the lowest free
/// slot, 0, 1 and 2 hold the standard descriptors, and no other file is open.
const FILE_FD: usize = 3;

/// The last slot in the table, which this program never opens
const UNUSED_FD: usize = 7;

const NO_TIMEOUT: u32 = u32::MAX;

/// READs in one round before the reader decides the close is never coming.
/// The file is 700 bytes and each READ takes up to 16, so anything past 44
/// is a READ at the end of the file.
const MAX_READS: usize = 100_000;

/// Turns of a spin loop before a thread decides its partner is gone
const SPIN_LIMIT: usize = 50_000_000;

/// Threads that have entered `main`; the value a thread sees is its role
static ARRIVED: AtomicUsize = AtomicUsize::new(0);
/// Rounds the reader has started: `k + 1` once round `k`'s file is open
static OPENED: AtomicUsize = AtomicUsize::new(0);
/// Rounds the closer has finished: `k + 1` once round `k`'s close returned
static CLOSED: AtomicUsize = AtomicUsize::new(0);
/// Closes that returned an error
static CLOSE_FAILURES: AtomicUsize = AtomicUsize::new(0);
/// Set by either thread to stop both
static ABORT: AtomicBool = AtomicBool::new(false);

/// The byte the kernel test wrote at `offset`. Must match
/// `probe_file_byte` in the kernel tests.
fn pattern(offset: usize) -> u8 {
    ((offset * 7 + 3) % 251) as u8
}

/// Spin until `counter` reaches `value`. False if the run was aborted or the
/// partner never got there.
fn wait_for(counter: &AtomicUsize, value: usize) -> bool {
    for _ in 0..SPIN_LIMIT {
        if counter.load(Ordering::Acquire) >= value {
            return true;
        }
        if ABORT.load(Ordering::Acquire) {
            return false;
        }
        spin_loop();
    }
    ABORT.store(true, Ordering::Release);
    false
}

/// The second thread: close each round's descriptor under the reader
fn closer() {
    for round in 0..ROUNDS {
        if !wait_for(&OPENED, round + 1) {
            return;
        }
        // Move the close around inside the reader's READs
        for _ in 0..(round % 16) * 40 {
            spin_loop();
        }
        // SAFETY: the reader holds an `Fd` for this number, which the
        // contract forbids. That is the case under test: the kernel must
        // cope with a descriptor closed by one thread while another uses it.
        if close(unsafe { Fd::from_raw(FILE_FD) }).is_err() {
            CLOSE_FAILURES.fetch_add(1, Ordering::AcqRel);
        }
        CLOSED.store(round + 1, Ordering::Release);
    }
}

/// The first thread: open and read each round until the close shows
fn reader() {
    // Wait for the kernel test to start the second thread. A timed READ of
    // standard input is the nearest thing to a sleep that a user program has.
    let mut tick = [0u8; 1];
    for _ in 0..1000 {
        if ARRIVED.load(Ordering::Acquire) >= 2 {
            break;
        }
        let _ = read(&STDIN, &mut tick, 10);
    }
    if ARRIVED.load(Ordering::Acquire) < 2 {
        ABORT.store(true, Ordering::Release);
        println!("RACE ABORT: the second thread never arrived");
        return;
    }

    // What the kernel says for a descriptor that is not open, to compare
    // against without naming ulib's error type
    let mut buf = [0u8; 16];
    // SAFETY: deliberately not upheld; the number is not an open descriptor.
    // Wrapped so that the forged `Fd` does not try to close it when dropped.
    let unused = ManuallyDrop::new(unsafe { Fd::from_raw(UNUSED_FD) });
    let Err(bad_fd) = read(&unused, &mut buf, NO_TIMEOUT) else {
        ABORT.store(true, Ordering::Release);
        println!("RACE ABORT: READ on an unopened descriptor succeeded");
        return;
    };

    let mut reads = 0;
    let mut wrong_bytes = 0;
    let mut unexpected_errors = 0;
    let mut rounds = 0;
    for round in 0..ROUNDS {
        // Wrapped: the closer closes this descriptor, so the reader's `Fd`
        // must not close the number a second time when it is dropped
        let file = match open(FILE, FileAccess::READ) {
            Ok(file) => ManuallyDrop::new(file),
            Err(e) => {
                ABORT.store(true, Ordering::Release);
                println!("RACE ABORT: open failed in round {}: {:?}", round, e);
                return;
            }
        };
        OPENED.store(round + 1, Ordering::Release);
        let mut offset = 0;
        let mut refused = false;
        for _ in 0..MAX_READS {
            match read(&file, &mut buf, NO_TIMEOUT) {
                Ok(n) => {
                    wrong_bytes += buf[..n.min(buf.len())]
                        .iter()
                        .enumerate()
                        .filter(|(i, byte)| **byte != pattern(offset + i))
                        .count();
                    offset += n;
                    reads += 1;
                }
                Err(e) => {
                    if e != bad_fd {
                        unexpected_errors += 1;
                    }
                    refused = true;
                    break;
                }
            }
        }
        if !refused {
            ABORT.store(true, Ordering::Release);
            println!("RACE ABORT: round {} was never closed", round);
            return;
        }
        // The next open reuses the number, so the closer must be done with it
        if !wait_for(&CLOSED, round + 1) {
            println!("RACE ABORT: the closer stopped in round {}", round);
            return;
        }
        rounds += 1;
    }

    println!("RACE rounds: {}", rounds);
    println!("RACE reads: {}", reads);
    println!("RACE wrong bytes: {}", wrong_bytes);
    println!("RACE unexpected errors: {}", unexpected_errors);
    println!(
        "RACE close failures: {}",
        CLOSE_FAILURES.load(Ordering::Acquire)
    );
    println!("RACE DONE");
}

/// All user programs _must_ export "main"
#[unsafe(no_mangle)]
pub extern "C" fn main() {
    match ARRIVED.fetch_add(1, Ordering::AcqRel) {
        0 => reader(),
        1 => closer(),
        _ => {}
    }
}
