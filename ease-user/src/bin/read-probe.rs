//! Test case - reads a file through ease-ulib and prints one line per case
//! with what it found, for the kernel test to check.
//!
//! The kernel test creates `READFILE.TXT` in the root first: 700 bytes, where
//! the byte at offset `i` is `pattern(i)`. 700 is more than one 512-byte
//! sector and more than five of the kernel's 128-byte READ buffers, so the
//! file cannot arrive in one call and the probe has to loop.
//!
//! Every byte the probe is handed is checked against the pattern at the
//! offset the probe has reached, so a READ that skips, repeats or loses
//! bytes shows up as mismatches, and one that stops early as a short total.
//!
//! Cases, in order:
//! - `small`: a 10-byte buffer gets the first 10 bytes and no more. Asked
//!   with a timeout of 0, which a file must ignore: the bytes are there.
//! - `second`: the file opened a second time starts at offset 0 again; each
//!   open has its own position.
//! - `rest`: a 200-byte buffer, looped until READ returns 0, gets the other
//!   690 bytes. No single READ may return more than was asked for.
//! - `end`: READ at the end of the file keeps returning 0.
//! - `closed`: READ on the descriptor after its close is refused.

#![no_std]
#![no_main]

use core::mem::ManuallyDrop;
use ease_ulib::{Fd, FileAccess, close, open, println, read};

const FILE: &str = "READFILE.TXT";

/// Length of the file the kernel test writes
const FILE_LEN: usize = 700;

/// The first descriptor `open` hands out: the table gives the lowest free
/// slot, and 0, 1 and 2 hold the standard descriptors.
const FIRST_FILE_FD: usize = 3;

/// No timeout: the value ease-ulib's `read` documents for "block until there
/// is at least one byte"
const NO_TIMEOUT: u32 = u32::MAX;

/// The byte the kernel test wrote at `offset`. Must match `read_probe_byte`
/// in the kernel test.
fn pattern(offset: usize) -> u8 {
    ((offset * 7 + 3) % 251) as u8
}

/// How many bytes of `bytes` differ from the file's contents at `offset`
fn mismatches(bytes: &[u8], offset: usize) -> usize {
    bytes
        .iter()
        .enumerate()
        .filter(|(i, byte)| **byte != pattern(offset + i))
        .count()
}

/// All user programs _must_ export "main"
#[unsafe(no_mangle)]
pub extern "C" fn main() {
    let Ok(file) = open(FILE, FileAccess::READ) else {
        println!("READ open: failed");
        return;
    };

    // A small buffer gets exactly its size from the start of the file
    let mut small = [0u8; 10];
    match read(&file, &mut small, 0) {
        Ok(n) => println!(
            "READ small: {} bytes, {} wrong",
            n,
            mismatches(&small[..n], 0)
        ),
        Err(e) => println!("READ small: {:?}", e),
    }
    let mut offset = small.len();

    // A second open of the same file has its own position
    match open(FILE, FileAccess::READ) {
        Ok(second) => {
            let mut buf = [0u8; 10];
            match read(&second, &mut buf, NO_TIMEOUT) {
                Ok(n) => println!(
                    "READ second: {} bytes, {} wrong",
                    n,
                    mismatches(&buf[..n], 0)
                ),
                Err(e) => println!("READ second: {:?}", e),
            }
            if let Err(e) = close(second) {
                println!("READ second close: {:?}", e);
            }
        }
        Err(e) => println!("READ second open: {:?}", e),
    }

    // The rest of the file, in as many READs as it takes
    let mut big = [0u8; 200];
    let mut wrong = 0;
    let mut reads = 0;
    let mut failed = false;
    // More READs than a correct kernel can need, so that a READ which never
    // reaches the end cannot hang the probe
    for _ in 0..FILE_LEN {
        match read(&file, &mut big, NO_TIMEOUT) {
            Ok(0) => break,
            Ok(n) if n > big.len() => {
                println!("READ rest: got {} bytes for a {}-byte buffer", n, big.len());
                failed = true;
                break;
            }
            Ok(n) => {
                wrong += mismatches(&big[..n], offset);
                offset += n;
                reads += 1;
            }
            Err(e) => {
                println!("READ rest: {:?} at offset {}", e, offset);
                failed = true;
                break;
            }
        }
    }
    if !failed {
        println!("READ rest: reached offset {}, {} wrong", offset, wrong);
        // 690 bytes cannot fit in one READ of a 200-byte buffer
        println!("READ rest looped: {}", reads > 1);
    }

    // The end of the file is not an error, however often it is asked
    for _ in 0..2 {
        match read(&file, &mut big, NO_TIMEOUT) {
            Ok(n) => println!("READ end: {} bytes", n),
            Err(e) => println!("READ end: {:?}", e),
        }
    }

    // A closed descriptor cannot be read
    if let Err(e) = close(file) {
        println!("READ close: {:?}", e);
    }
    // SAFETY: deliberately not upheld. The number was closed on the line
    // above, and the case is that the kernel refuses it. Wrapped so that the
    // forged `Fd` does not close the number again when it is dropped.
    let closed = ManuallyDrop::new(unsafe { Fd::from_raw(FIRST_FILE_FD) });
    match read(&closed, &mut big, NO_TIMEOUT) {
        Ok(n) => println!("READ closed: {} bytes", n),
        Err(e) => println!("READ closed: {:?}", e),
    }

    println!("READ DONE");
}
