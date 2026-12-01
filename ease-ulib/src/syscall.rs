//! System calls

use core::num::NonZeroUsize;
use core::{arch::asm, mem::ManuallyDrop};
use ease_abi::{Error, FileAccess, fds, syscall};

/// File descriptor newtype
///
/// Note this is not Copy. It is created by the relevant syscalls, e.g. [open]
/// [Fd] has a custom `Drop` that makes the CLOSE syscall on the file descriptor.
pub struct Fd(usize);

impl Fd {
    /// Create a file descriptor from a raw usize
    ///
    /// Dropping will make a CLOSE syscall.
    ///
    /// # Safety
    /// Caller must ensure the given file descriptor value is owned by this process and
    /// no other [Fd] exists with the same value.
    pub unsafe fn from_raw(fd_val: usize) -> Self {
        Self(fd_val)
    }
}

impl Drop for Fd {
    fn drop(&mut self) {
        let _ = ecall1(syscall::CLOSE, self.0);
    }
}

/// The standard IN file descriptor. Wrapped in ManuallyDrop as we do not want to inadvertently drop a standard fd.
pub const STDIN: ManuallyDrop<Fd> = ManuallyDrop::new(Fd(ease_abi::fds::STDIN));
/// The standard OUT file descriptor. Wrapped in ManuallyDrop as we do not want to inadvertently drop a standard fd.
pub const STDOUT: ManuallyDrop<Fd> = ManuallyDrop::new(Fd(ease_abi::fds::STDOUT));
/// The standard ERROR file descriptor. Wrapped in ManuallyDrop as we do not want to inadvertently drop a standard fd.
pub const STDERR: ManuallyDrop<Fd> = ManuallyDrop::new(Fd(ease_abi::fds::STDERR));

/// Change working directory
pub fn chdir(path: &str) -> Result<(), Error> {
    ecall2(syscall::CHDIR, path.as_ptr().addr(), path.len()).map(|_| ())
}

/// Close a file
pub fn close(fd: Fd) -> Result<(), Error> {
    // We don't want to call Fd::drop here as the ecall will close the file
    let fd = ManuallyDrop::<Fd>::new(fd);
    ecall1(syscall::CLOSE, fd.0).map(|_| ())
}

/// Open a file
pub fn open(path: &str, access: FileAccess) -> Result<Fd, Error> {
    ecall3(
        syscall::OPEN,
        path.as_ptr().addr(),
        path.len(),
        access.raw(),
    )
    .map(Fd)
}

/// Print a single u8 byte to standard out
pub fn put_char(ch: u8) -> Result<(), Error> {
    let buf = [ch; 1];
    ecall3(syscall::WRITE, fds::STDOUT, buf.as_ptr().addr(), 1).map(|_| ())
}

/// Fill a user slice buffer from the file descriptor `fd`.
///
/// Takes a timeout parameter in milliseconds. If this is set to `0`,
/// the function returns immediately. If it is set to `u32::MAX` there
/// is no timeout and the thread blocks until it has read at least one byte.
/// If the file descriptor is for a file the timeout is ignored.
///
/// Returns the number of bytes received. For an end of file, zero bytes are returned.
///
/// The read buffer is capped at 128 bytes.
pub fn read(fd: &Fd, buf: &mut [u8], timeout: u32) -> Result<usize, Error> {
    ecall4(
        syscall::READ,
        fd.0,
        buf.as_mut_ptr().addr(),
        buf.len(),
        timeout as usize,
    )
}

/// Write a buffer from a user slice to file descriptor `fd`.
///
/// Writes as many bytes as permitted by the syscall.
/// Returns the number of bytes written on success
/// or holds an `Error` on failure.
pub fn write(fd: &Fd, buf: &[u8]) -> Result<usize, Error> {
    ecall3(syscall::WRITE, fd.0, buf.as_ptr().addr(), buf.len())
}

/// Writes the complete buffer in a user slice to file descriptor `fd`.
/// Loops over [write()] until the buffer is empty.
///
/// Returns `Ok(())` on success or `Err(Error)` on failure.
pub fn write_all(fd: &Fd, buf: &[u8]) -> Result<(), Error> {
    let mut idx = 0;
    while idx < buf.len() {
        let bytes_written = write(fd, &buf[idx..])?;
        if bytes_written == 0 {
            return Err(Error::WriteZero);
        }; // We aren't making any progress
        idx += bytes_written;
        if idx > buf.len() {
            panic!("written more bytes than buffer holds");
        }
    }
    Ok(())
}

/// Exit a process
pub fn exit() -> ! {
    let _ = ecall0(syscall::EXIT);
    unsafe { asm!("unimp", options(noreturn)) };
}

/// Memory region
pub struct Region {
    pub base: NonZeroUsize,
    pub size: NonZeroUsize,
}

/// Request heap memory from the kernel
pub(crate) fn request_heap(size: usize) -> Result<Region, Error> {
    let (base, size) = ecall1_ret2(syscall::ALLOC, size)?;
    Ok(Region {
        base: NonZeroUsize::try_from(base)
            .expect("kernel should not give a zero base address for allocation"),
        size: NonZeroUsize::try_from(size)
            .expect("kernel should not give a zero size for the allocated region"),
    })
}

//  ECALLs

/// Common syscall asm and error decoded for zero argument syscalls
/// `error` in a0, `value` in a1, zero means success
fn ecall0(syscall: usize) -> Result<usize, Error> {
    let error: usize;
    let value: usize;
    unsafe {
        asm!(
            "ecall",
             clobber_abi("C"),
             out("a0") error,
             out("a1") value,
             in("a7") syscall,
        );
    }
    if error == 0 {
        Ok(value)
    } else {
        Err(Error::try_from(error).expect("kernel returned an unknown error code"))
    }
}

/// Common syscall asm and error decoded for single argument syscalls.
///
/// Returns a Result with an `Ok(value)` on success
fn ecall1(syscall: usize, arg0: usize) -> Result<usize, Error> {
    let error: usize;
    let value: usize;
    unsafe {
        asm!(
            "ecall",
             clobber_abi("C"),
             inout("a0") arg0 => error,
             out("a1") value,
             in("a7") syscall,
        );
    }
    if error == 0 {
        Ok(value)
    } else {
        Err(Error::try_from(error).expect("kernel returned an unknown error code"))
    }
}

/// Common syscall asm and error decoded for one argument syscalls with two arguments returned.
/// Returns an error code in a0, or if a0 is zero returns `val1` in a1 and `val2` in `a2`
fn ecall1_ret2(syscall: usize, arg: usize) -> Result<(usize, usize), Error> {
    let error: usize;
    let val1: usize;
    let val2: usize;
    unsafe {
        asm!(
            "ecall",
             clobber_abi("C"),
             inout("a0") arg => error,
             out("a1") val1,
             out("a2") val2,
             in("a7") syscall,
        );
    }
    if error == 0 {
        Ok((val1, val2))
    } else {
        Err(Error::try_from(error).expect("kernel returned an unknown error code"))
    }
}

/// Common syscall asm and error decoded for two argument syscalls.
///
/// Returns a Result with an `Ok(value)` on success
fn ecall2(syscall: usize, arg0: usize, arg1: usize) -> Result<usize, Error> {
    let error: usize;
    let value: usize;
    unsafe {
        asm!(
            "ecall",
             clobber_abi("C"),
             inout("a0") arg0 => error,
             inout("a1") arg1 => value,
             in("a7") syscall,
        );
    }
    if error == 0 {
        Ok(value)
    } else {
        Err(Error::try_from(error).expect("kernel returned an unknown error code"))
    }
}

/// Common syscall asm and error decoded for three-argument syscalls
///
/// Returns `Ok(usize)` on success or an `Error` on failure.
fn ecall3(syscall: usize, arg0: usize, arg1: usize, arg2: usize) -> Result<usize, Error> {
    let error: usize;
    let value: usize;
    unsafe {
        asm!(
            "ecall",
             clobber_abi("C"),
             inout("a0") arg0 => error,
             inout("a1") arg1 => value,
             in("a2") arg2,
             in("a7") syscall,
        );
    }
    if error == 0 {
        Ok(value)
    } else {
        Err(Error::try_from(error).expect("kernel returned an unknown error code"))
    }
}

/// Common syscall asm and error decoded for four-argument syscalls
///
/// Returns `Ok(usize)` on success or an `Error` on failure.
fn ecall4(
    syscall: usize,
    arg0: usize,
    arg1: usize,
    arg2: usize,
    arg3: usize,
) -> Result<usize, Error> {
    let error: usize;
    let value: usize;
    unsafe {
        asm!(
            "ecall",
             clobber_abi("C"),
             inout("a0") arg0 => error,
             inout("a1") arg1 => value,
             in("a2") arg2,
             in("a3") arg3,
             in("a7") syscall,
        );
    }
    if error == 0 {
        Ok(value)
    } else {
        Err(Error::try_from(error).expect("kernel returned an unknown error code"))
    }
}

unsafe extern "C" {
    /// Common "main" exported by all user programs
    /// This is picked up by _start and run once, followed by exit.
    fn main();
}
/// Start function ensures we run the user program then exit cleanly
///
/// Linker script ensures that _start is at the beginning of .text
#[unsafe(no_mangle)]
#[unsafe(link_section = ".text._start")]
pub extern "C" fn _start() -> ! {
    unsafe { main() };
    exit()
}

/// Struct that prints via syscall::WRITE to STDOUT
pub struct Writer;

impl core::fmt::Write for Writer {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        write_all(&STDOUT, s.as_bytes()).map_err(|_| core::fmt::Error)?;
        Ok(())
    }
}
