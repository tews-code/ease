//! Test case - calls `close` through ease-ulib and prints one line per case
//! with what came back, for the kernel test to check.
//!
//! The kernel test creates `CLOSEME.TXT` in the root first.
//!
//! Each line is `CLOSE <case>: ok` or `CLOSE <case>: <error>`. The probe is
//! in two halves with a pause between them:
//!
//! 1. File cases. A file that is open must close, and its descriptor must
//!    then be dead: closing the same number again is refused, as is a number
//!    that was never opened and one outside the table. Opening and closing
//!    more times than the table has slots must never run out of slots.
//! 2. The pause: the probe prints `CLOSE HOLD` and waits for one byte on
//!    standard input, with every file closed and the process still alive.
//!    The kernel test uses the pause to check that the file really is closed
//!    (not just that the descriptor is gone), then sends the byte.
//! 3. Standard input cases. Closing it must succeed, after which reading it
//!    and closing it again are both refused.
//!
//! `ease_ulib::Fd` is not `Copy` and `close` takes it by value, so safe code
//! cannot name a descriptor it has closed. The refused cases forge one with
//! `Fd::from_raw`, which is what that function is for. Every forged `Fd` here
//! is handed straight to `close`, which consumes it, so none is left to close
//! itself when dropped.

#![no_std]
#![no_main]

use core::fmt::Debug;
use core::mem::ManuallyDrop;
use ease_ulib::{Fd, FileAccess, STDIN, close, open, println, read};

const FILE: &str = "CLOSEME.TXT";

/// The first descriptor `open` hands out: the table gives the lowest free
/// slot, and 0, 1 and 2 hold the standard descriptors.
const FIRST_FILE_FD: usize = 3;

/// The last slot in the table (ease_abi::MAX_OPEN_FILES - 1). The probe never
/// has more than one file open, so this slot is never used.
const LAST_FD: usize = 7;

/// More open and close pairs than the table has slots
const CYCLES: usize = 16;

/// How long the pause waits for its byte, in milliseconds
const HOLD_TIMEOUT_MS: u32 = 30_000;

/// Print the outcome of one case.
///
/// Generic over both sides so that the probe needs nothing from ulib but the
/// Debug text of its errors.
fn report<T, E: Debug>(case: &str, result: Result<T, E>) {
    match result {
        Ok(_) => println!("CLOSE {}: ok", case),
        Err(e) => println!("CLOSE {}: {:?}", case, e),
    }
}

/// Open the test file and close it again
fn open_then_close() -> Result<(), impl Debug> {
    open(FILE, FileAccess::READ).and_then(close)
}

/// All user programs _must_ export "main"
#[unsafe(no_mangle)]
pub extern "C" fn main() {
    // An open file closes
    report("file", open_then_close());

    // The descriptor is dead once closed. The file above was the only one
    // open, so this open gets the same slot back, and after its close the
    // number refers to nothing.
    report("again", open_then_close());
    // SAFETY: deliberately not upheld. The number was closed on the line
    // above, and the case is that the kernel refuses it.
    report("twice", close(unsafe { Fd::from_raw(FIRST_FILE_FD) }));

    // Numbers that were never a descriptor
    // SAFETY: deliberately not upheld, as above
    report("unopened", close(unsafe { Fd::from_raw(LAST_FD) }));
    // SAFETY: deliberately not upheld, as above
    report("out-of-range", close(unsafe { Fd::from_raw(LAST_FD + 1) }));
    // SAFETY: deliberately not upheld, as above
    report("huge", close(unsafe { Fd::from_raw(usize::MAX) }));

    // Closing gives the slot back: this would stop at the sixth open if not
    let mut cycles = 0;
    let mut failed = None;
    for _ in 0..CYCLES {
        match open_then_close() {
            Ok(()) => cycles += 1,
            Err(e) => {
                failed = Some(e);
                break;
            }
        }
    }
    match failed {
        None => println!("CLOSE cycles {}: ok", cycles),
        Some(e) => println!("CLOSE cycles {}: {:?}", cycles, e),
    }

    // The pause: nothing is open, and the process is alive
    println!("CLOSE HOLD");
    let mut byte = [0u8; 1];
    report("hold", read(&STDIN, &mut byte, HOLD_TIMEOUT_MS));

    // A standard descriptor closes like any other, and is then dead. ulib
    // hands them out wrapped so that they are never closed by being dropped;
    // closing one on purpose means taking it out of the wrapper first.
    report("stdin", close(ManuallyDrop::into_inner(STDIN)));
    report("read-closed-stdin", read(&STDIN, &mut byte, 0));
    report("stdin-twice", close(ManuallyDrop::into_inner(STDIN)));

    println!("CLOSE DONE");
}
