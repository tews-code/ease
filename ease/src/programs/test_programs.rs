//! User programs used only by the kernel tests
//!
//! Flash programs are `extern "C"` functions placed in `.user_text`, which
//! the loader copies into the user text window. They run in U-mode, so
//! they must not call into `core` or any other kernel text: fixed-size
//! arrays and index loops only, and syscalls through the raw helpers at
//! the end of this file. A Flash program that returns lands in
//! [`user_exit`]. The table also lists the test blobs built by ease-user.
//!
//! This whole module, and with it [`Image::Flash`], is compiled only in
//! test builds.

use core::arch::naked_asm;

use ease_abi::{fds::STDIN, syscall};

use super::{Image, Program};

pub(super) const PROGRAMS: &[Program] = &[
    Program {
        name: "wait-exit",
        image: Image::Blob(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../ease-user/target/riscv32imac-unknown-none-elf/debug/",
            "wait-exit.bin"
        ))),
    },
    Program {
        name: "echo",
        image: Image::Flash(echo),
    },
    Program {
        name: "user_canary_stomp",
        image: Image::Flash(user_canary_stomp),
    },
    Program {
        name: "user_mutex_block",
        image: Image::Flash(user_mutex_block),
    },
    Program {
        name: "user_fault_now",
        image: Image::Flash(user_fault_now),
    },
    Program {
        name: "user_return_test",
        image: Image::Flash(user_return_test),
    },
    Program {
        name: "user_spin_forever",
        image: Image::Flash(user_spin_forever),
    },
    Program {
        name: "user_test",
        image: Image::Flash(user_test),
    },
    Program {
        name: "user_register_probe",
        image: Image::Flash(user_register_probe),
    },
    Program {
        name: "user_write_probe",
        image: Image::Flash(user_write_probe),
    },
    Program {
        name: "user_read_probe",
        image: Image::Flash(user_read_probe),
    },
    Program {
        name: "user_read_split_probe",
        image: Image::Flash(user_read_split_probe),
    },
    Program {
        name: "user_read_timeout_probe",
        image: Image::Flash(user_read_timeout_probe),
    },
    Program {
        name: "user_read_timed_input_probe",
        image: Image::Flash(user_read_timed_input_probe),
    },
    Program {
        name: "user_chdir_probe",
        image: Image::Flash(user_chdir_probe),
    },
    Program {
        name: "user_alloc_probe",
        image: Image::Flash(user_alloc_probe),
    },
    Program {
        name: "user_alloc_overrun_probe",
        image: Image::Flash(user_alloc_overrun_probe),
    },
    Program {
        name: "user_print_probe",
        image: Image::Flash(user_print_probe),
    },
    Program {
        name: "print-probe",
        image: Image::Blob(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../ease-user/target/riscv32imac-unknown-none-elf/debug/",
            "print-probe.bin"
        ))),
    },
    Program {
        name: "flood-probe",
        image: Image::Blob(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../ease-user/target/riscv32imac-unknown-none-elf/debug/",
            "flood-probe.bin"
        ))),
    },
    Program {
        name: "heap-probe",
        image: Image::Blob(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../ease-user/target/riscv32imac-unknown-none-elf/debug/",
            "heap-probe.bin"
        ))),
    },
    Program {
        name: "open-probe",
        image: Image::Blob(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../ease-user/target/riscv32imac-unknown-none-elf/debug/",
            "open-probe.bin"
        ))),
    },
    Program {
        name: "close-probe",
        image: Image::Blob(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../ease-user/target/riscv32imac-unknown-none-elf/debug/",
            "close-probe.bin"
        ))),
    },
    Program {
        name: "read-probe",
        image: Image::Blob(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../ease-user/target/riscv32imac-unknown-none-elf/debug/",
            "read-probe.bin"
        ))),
    },
    Program {
        name: "race-probe",
        image: Image::Blob(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../ease-user/target/riscv32imac-unknown-none-elf/debug/",
            "race-probe.bin"
        ))),
    },
];

/// Echos character read from std in until `x` at which point it quits
#[unsafe(link_section = ".user_text")]
pub extern "C" fn echo() {
    let mut buf = [0u8; 16];
    loop {
        let (error, bytes_copied) = user_read(STDIN, buf.as_mut_ptr().addr(), buf.len());
        if error == 0 {
            let mut idx = 0;
            while idx < bytes_copied && idx < buf.len() {
                let byte = buf[idx];
                if byte == b'x' {
                    user_exit();
                }
                user_put_char(byte as usize);
                idx += 1;
            }
        }
    }
}

#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_test() {
    unsafe {
        core::arch::asm!(
            "ecall",
            in("a7") syscall::EXIT,
        );
    }
    loop {
        core::hint::spin_loop();
    }
}

/// Issues the test-only TEST_MUTEX_BLOCK syscall: the kernel side takes
/// a static mutex and parks holding it on a never-signalled completion.
/// Used by the boundary-kill test to prove that fault-killing the
/// holder frees the mutex (guard dropped via Err propagation) instead
/// of orphaning it. In non-test builds the syscall number is unknown
/// to the kernel, so this program is never spawned outside tests.
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_mutex_block() {
    unsafe {
        core::arch::asm!(
            "ecall",
            in("a7") syscall::TEST_MUTEX_BLOCK,
        );
    }
    loop {
        core::hint::spin_loop();
    }
}

/// Overwrites the canary word at the base of its own user stack — legal
/// under PMP, since the stack is the program's own memory — then spins
/// until preempted. The scheduler's slice_ended canary check must catch
/// the corruption and fault-kill the whole process. The stack base is
/// found by rounding sp down to the stack's 4KB size class (valid
/// because buddy regions are size-aligned); the `sp - 1` keeps the
/// rounding inside the region even if sp still sits exactly at the top.
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_canary_stomp() {
    unsafe {
        let sp: usize;
        core::arch::asm!("mv {}, sp", out(reg) sp);
        core::ptr::write_volatile(((sp - 1) & !0xFFF) as *mut usize, 0);
    }
    loop {
        core::hint::spin_loop();
    }
}

/// Takes a PMP access fault immediately: no user region covers low
/// memory, so the load traps. Used by the fault-kills-process test.
/// (Reads address 4 rather than 0 so we exercise an ordinary unmapped
/// access, not anything null-pointer-special.)
#[allow(clippy::manual_dangling_ptr)]
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_fault_now() {
    unsafe {
        core::ptr::read_volatile(4 as *const u32);
    }
    loop {
        core::hint::spin_loop();
    }
}

/// Executes an illegal instruction immediately: `unimp` is a guaranteed
/// invalid encoding, so this traps as ILLEGAL_INSTRUCTION rather than a
/// PMP access fault. Used by the illegal-instruction-kills-process test
/// to prove U-mode illegal instructions fault-kill the process instead
/// of panicking the kernel.
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_illegal_now() {
    unsafe {
        core::arch::asm!("unimp");
    }
    loop {
        core::hint::spin_loop();
    }
}

/// Spins forever and never exits — only dies if the kernel kills it.
/// Used to prove fault-kill reaches sibling threads.
#[allow(dead_code)]
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_spin_forever() {
    loop {
        core::hint::spin_loop();
    }
}

/// A user thread that does a little work and returns normally — no explicit
/// `ecall`. The `ret` lands in [`user_exit`] (by TrapFrame::init_for_user_entry), which issues the EXIT syscall, so this still exits cleanly.
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_return_test() {
    core::hint::black_box(0u32);
}

/// Number of registers [`user_register_probe`] checks: s0–s11, t0–t6, a2–a7.
const PROBE_REGS: usize = 25;

/// Length the register probe passes to READ in a2: one byte, so it fits the
/// scratch slot at 52(sp). Not zero, so the probe can tell that the kernel
/// wrote a2 (the third result register, zero for READ) from a2 left alone.
const REG_PROBE_READ_LEN: usize = 1;

/// Expected value of probe register `i` after the syscall. Distinct per
/// register so a swap shows up, and distinct per class so a stale value
/// from another register is recognisable in the mismatch mask.
#[unsafe(link_section = ".user_text")]
extern "C" fn probe_expected(i: usize) -> usize {
    if i < 12 {
        0x5000_0000 + i // s0..s11
    } else if i < 19 {
        0x7000_0000 + (i - 12) // t0..t6
    } else if i == 19 {
        0 // a2 is a result register: READ has no second value, so zero
    } else if i == 20 {
        u32::MAX as usize // a3 carried READ's timeout argument: no timeout
    } else if i < 24 {
        0x6000_0000 + (i - 19 + 2) // a4..a6
    } else {
        syscall::READ // a7 carried the syscall number
    }
}

/// Regression test for the single trap-return path: a blocking syscall must
/// hand back every register except the three result registers a0–a2.
///
/// Loads a distinctive value into s0–s11 (callee-saved: the user ABI relies
/// on these surviving) and into t0–t6 and a4–a6 (caller-saved: the full
/// frame restore preserves them too), blocks in READ on stdin until the
/// kernel test injects a byte, then dumps all 25 registers and compares.
/// a0–a3 and a7 carry READ's arguments (a2 = [`REG_PROBE_READ_LEN`], read
/// into a scratch byte in the probe's stack frame; a3 = no timeout). a0–a2
/// are the syscall's result registers: a0 and a1 are not checked, and a2
/// must come back zero because READ has no second value. a3 and a7 must
/// still come back unchanged. All match:
/// exits cleanly. Any mismatch: prints REG MISMATCH with a bitmask (bit i =
/// register i in [`probe_expected`]'s order) and spins, so the kernel-side
/// test times out and the console says why.
///
/// Everything runs from `.user_text`: no calls into `core`, which lives in
/// kernel text that U-mode cannot execute.
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_register_probe() {
    // Uninitialised on purpose: zero-filling an array this size becomes a
    // memset call into kernel text. The asm writes every slot before it is read.
    let mut regs = core::mem::MaybeUninit::<[usize; PROBE_REGS]>::uninit();
    unsafe {
        core::arch::asm!(
            // We own s0–s11 for the duration: save the compiler's copies
            "addi sp, sp, -64",
            "sw s0,   0(sp)", "sw s1,   4(sp)", "sw s2,   8(sp)", "sw s3,  12(sp)",
            "sw s4,  16(sp)", "sw s5,  20(sp)", "sw s6,  24(sp)", "sw s7,  28(sp)",
            "sw s8,  32(sp)", "sw s9,  36(sp)", "sw s10, 40(sp)", "sw s11, 44(sp)",
            // The dump buffer pointer arrives in a0, which the syscall
            // overwrites with its error code, so park it on the stack
            "sw a0,  48(sp)",
            // Distinctive value per register
            "li s0, 0x50000000", "li s1, 0x50000001", "li s2,  0x50000002", "li s3,  0x50000003",
            "li s4, 0x50000004", "li s5, 0x50000005", "li s6,  0x50000006", "li s7,  0x50000007",
            "li s8, 0x50000008", "li s9, 0x50000009", "li s10, 0x5000000a", "li s11, 0x5000000b",
            "li t0, 0x70000000", "li t1, 0x70000001", "li t2, 0x70000002", "li t3, 0x70000003",
            "li t4, 0x70000004", "li t5, 0x70000005", "li t6, 0x70000006",
            "li a4, 0x60000004", "li a5, 0x60000005",
            "li a6, 0x60000006",
            // READ(stdin, scratch byte at 52(sp), REG_PROBE_READ_LEN, no timeout)
            "li a0, {stdin}",
            "addi a1, sp, 52",
            "li a2, {read_len}",
            "li a3, -1", // u32::MAX: block with no timeout
            "li a7, {read}",
            // Block until the kernel test injects a byte
            "ecall",
            // Dump every register under test before touching any of them
            "lw a0,  48(sp)",
            "sw s0,   0(a0)", "sw s1,   4(a0)", "sw s2,   8(a0)", "sw s3,  12(a0)",
            "sw s4,  16(a0)", "sw s5,  20(a0)", "sw s6,  24(a0)", "sw s7,  28(a0)",
            "sw s8,  32(a0)", "sw s9,  36(a0)", "sw s10, 40(a0)", "sw s11, 44(a0)",
            "sw t0,  48(a0)", "sw t1,  52(a0)", "sw t2,  56(a0)", "sw t3,  60(a0)",
            "sw t4,  64(a0)", "sw t5,  68(a0)", "sw t6,  72(a0)",
            "sw a2,  76(a0)", "sw a3,  80(a0)", "sw a4,  84(a0)", "sw a5,  88(a0)",
            "sw a6,  92(a0)", "sw a7,  96(a0)",
            // Give the compiler its callee-saved registers back
            "lw s0,   0(sp)", "lw s1,   4(sp)", "lw s2,   8(sp)", "lw s3,  12(sp)",
            "lw s4,  16(sp)", "lw s5,  20(sp)", "lw s6,  24(sp)", "lw s7,  28(sp)",
            "lw s8,  32(sp)", "lw s9,  36(sp)", "lw s10, 40(sp)", "lw s11, 44(sp)",
            "addi sp, sp, 64",
            stdin = const STDIN,
            read_len = const REG_PROBE_READ_LEN,
            read = const syscall::READ,
            inout("a0") regs.as_mut_ptr().cast::<usize>() => _,
            out("a1") _, out("a2") _, out("a3") _, out("a4") _, out("a5") _,
            out("a6") _, out("a7") _,
            out("t0") _, out("t1") _, out("t2") _, out("t3") _, out("t4") _,
            out("t5") _, out("t6") _,
        );
    }
    // Safety: the asm stored all PROBE_REGS slots
    let regs = unsafe { regs.assume_init_ref() };
    let mut mismatch: usize = 0;
    let mut i = 0;
    while i < PROBE_REGS {
        if regs[i] != probe_expected(i) {
            mismatch |= 1 << i;
        }
        i += 1;
    }
    if mismatch == 0 {
        // Positive signal for the kernel-side test: a fault-kill would also
        // drain the process, so a clean exit alone proves nothing
        const OK: [u8; 7] = *b"REG OK\n";
        let mut i = 0;
        while i < 7 {
            user_put_char(OK[i] as usize);
            i += 1;
        }
        user_exit();
    }
    // Fixed-size arrays and index loops only: `.len()` and iterators are
    // calls into core, which U-mode cannot execute
    const MSG: [u8; 15] = *b"REG MISMATCH 0x";
    let mut i = 0;
    while i < 15 {
        user_put_char(MSG[i] as usize);
        i += 1;
    }
    let mut shift = 32;
    while shift > 0 {
        shift -= 4;
        // Computed, not looked up: a table indexed at run time is placed in
        // kernel rodata, which U-mode cannot read
        let nibble = (mismatch >> shift) & 0xf;
        let digit = if nibble < 10 {
            b'0' as usize + nibble
        } else {
            b'a' as usize + nibble - 10
        };
        user_put_char(digit);
    }
    user_put_char(b'\n' as usize);
    // Not `spin_loop()`: that is a call into core, which U-mode cannot execute
    loop {
        unsafe { core::arch::asm!("nop") };
    }
}

/// Length of the probe's long buffer: longer than any sensible per-call
/// kernel WRITE buffer, so the kernel must return a short count.
const WRITE_PROBE_LONG: usize = 160;

/// Exercises the WRITE syscall from U-mode and prints a verdict for the
/// kernel-side test: `WRITE OK` on success, otherwise `WRITE FAIL 0x<mask>`
/// with one bit per failed step, then exits.
///
/// Buffers live on the user stack (the only writable user memory a Flash
/// program has) and are filled byte by byte: zero-filling or copying an
/// array would become a memset/memcpy call into kernel text, which U-mode
/// cannot execute.
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_write_probe() {
    use ease_abi::Error;
    let mut short = core::mem::MaybeUninit::<[u8; 8]>::uninit();
    let short_ptr = short.as_mut_ptr().cast::<u8>();
    let mut long = core::mem::MaybeUninit::<[u8; WRITE_PROBE_LONG]>::uninit();
    let long_ptr = long.as_mut_ptr().cast::<u8>();
    unsafe {
        core::arch::asm!(
            // short = "[write]\n"
            "li t0, '['", "sb t0, 0({s})",
            "li t0, 'w'", "sb t0, 1({s})",
            "li t0, 'r'", "sb t0, 2({s})",
            "li t0, 'i'", "sb t0, 3({s})",
            "li t0, 't'", "sb t0, 4({s})",
            "li t0, 'e'", "sb t0, 5({s})",
            "li t0, ']'", "sb t0, 6({s})",
            "li t0, 10",  "sb t0, 7({s})",
            // long = "=" * (WRITE_PROBE_LONG - 1) + "\n"
            "li t0, '='",
            "mv t1, {l}",
            "addi t2, {l}, {last}",
            "1:",
            "sb t0, 0(t1)",
            "addi t1, t1, 1",
            "bne t1, t2, 1b",
            "li t0, 10", "sb t0, 0(t1)",
            s = in(reg) short_ptr,
            l = in(reg) long_ptr,
            last = const WRITE_PROBE_LONG - 1,
            out("t0") _, out("t1") _, out("t2") _,
        );
    }
    let short_addr = short_ptr as usize;
    let mut fail: usize = 0;
    // 0: a valid stack buffer on stdout is written in full
    if user_write(1, short_addr, 8) != (0, 8) {
        fail |= 1 << 0;
    }
    // 1: stderr is accepted too
    if user_write(2, short_addr, 8) != (0, 8) {
        fail |= 1 << 1;
    }
    // 2: an in-range but empty fd slot is refused without touching the buffer
    if user_write(7, short_addr, 8) != (Error::BadFd as usize, 0) {
        fail |= 1 << 2;
    }
    // 3: a buffer outside the process's memory is refused
    if user_write(1, 0x1000, 8) != (Error::BadBuffer as usize, 0) {
        fail |= 1 << 3;
    }
    // 4: zero length succeeds and writes nothing
    if user_write(1, short_addr, 0) != (0, 0) {
        fail |= 1 << 4;
    }
    // 5: a buffer longer than the kernel's per-call limit is a short count
    let (error, written) = user_write(1, long_ptr as usize, WRITE_PROBE_LONG);
    if error != 0 || written == 0 || written >= WRITE_PROBE_LONG {
        fail |= 1 << 5;
    }
    // 6: an open fd of the wrong kind (0 is the keyboard) is refused
    if user_write(0, short_addr, 8) != (Error::BadFd as usize, 0) {
        fail |= 1 << 6;
    }
    // 7: the first fd past the kernel's table (ease_abi::MAX_OPEN_FILES = 8) is refused
    if user_write(8, short_addr, 8) != (Error::BadFd as usize, 0) {
        fail |= 1 << 7;
    }
    // 8: a wildly out-of-range fd is refused, not a kernel panic
    if user_write(usize::MAX, short_addr, 8) != (Error::BadFd as usize, 0) {
        fail |= 1 << 8;
    }
    user_put_char(b'\n' as usize);
    if fail == 0 {
        // Positive signal for the kernel-side test: a fault-kill would also
        // drain the process, so a clean exit alone proves nothing
        const OK: [u8; 9] = *b"WRITE OK\n";
        let mut i = 0;
        while i < 9 {
            user_put_char(OK[i] as usize);
            i += 1;
        }
    } else {
        const MSG: [u8; 13] = *b"WRITE FAIL 0x";
        let mut i = 0;
        while i < 13 {
            user_put_char(MSG[i] as usize);
            i += 1;
        }
        let mut shift = 12;
        while shift > 0 {
            shift -= 4;
            // Computed, not looked up: a table indexed at run time is placed in
            // kernel rodata, which U-mode cannot read
            let nibble = (fail >> shift) & 0xf;
            let digit = if nibble < 10 {
                b'0' as usize + nibble
            } else {
                b'a' as usize + nibble - 10
            };
            user_put_char(digit);
        }
        user_put_char(b'\n' as usize);
    }
    user_exit();
}

/// Exercises the READ syscall's refusal paths from U-mode and prints a
/// verdict for the kernel-side test: `READ OK` on success, otherwise
/// `READ FAIL 0x<mask>` with one bit per failed step, then exits.
///
/// None of these calls may block: each is refused (or, for zero length,
/// satisfied) before READ waits for input. The zero-length check runs last
/// so that if it wrongly blocks, the probe never exits and the kernel-side
/// test names that as the likely cause.
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_read_probe() {
    use ease_abi::Error;
    let mut buf = core::mem::MaybeUninit::<[u8; 8]>::uninit();
    let buf_addr = buf.as_mut_ptr().cast::<u8>() as usize;
    // Our own code: readable and executable by U-mode, but not writable
    let text_addr = user_read_probe as *const () as usize;
    let mut fail: usize = 0;
    // 0: stdout is an open fd of the wrong kind (console output)
    if user_read(1, buf_addr, 8) != (Error::BadFd as usize, 0) {
        fail |= 1 << 0;
    }
    // 1: stderr is an open fd of the wrong kind (debug console)
    if user_read(2, buf_addr, 8) != (Error::BadFd as usize, 0) {
        fail |= 1 << 1;
    }
    // 2: an in-range but empty fd slot is refused
    if user_read(7, buf_addr, 8) != (Error::BadFd as usize, 0) {
        fail |= 1 << 2;
    }
    // 3: the first fd past the kernel's table (ease_abi::MAX_OPEN_FILES = 8) is refused
    if user_read(8, buf_addr, 8) != (Error::BadFd as usize, 0) {
        fail |= 1 << 3;
    }
    // 4: a wildly out-of-range fd is refused, not a kernel panic
    if user_read(usize::MAX, buf_addr, 8) != (Error::BadFd as usize, 0) {
        fail |= 1 << 4;
    }
    // 5: a buffer outside the process's memory is refused
    if user_read(0, 0x1000, 8) != (Error::BadBuffer as usize, 0) {
        fail |= 1 << 5;
    }
    // 6: a readable but not writable buffer (our own text) is refused:
    // READ writes into the buffer, so it must demand W, not R
    if user_read(0, text_addr, 8) != (Error::BadBuffer as usize, 0) {
        fail |= 1 << 6;
    }
    // 7: zero length succeeds at once with nothing read (must not block)
    if user_read(0, buf_addr, 0) != (0, 0) {
        fail |= 1 << 7;
    }
    user_put_char(b'\n' as usize);
    if fail == 0 {
        const OK: [u8; 8] = *b"READ OK\n";
        let mut i = 0;
        while i < 8 {
            user_put_char(OK[i] as usize);
            i += 1;
        }
    } else {
        const MSG: [u8; 12] = *b"READ FAIL 0x";
        let mut i = 0;
        while i < 12 {
            user_put_char(MSG[i] as usize);
            i += 1;
        }
        let mut shift = 12;
        while shift > 0 {
            shift -= 4;
            // Computed, not looked up: a table indexed at run time is placed in
            // kernel rodata, which U-mode cannot read
            let nibble = (fail >> shift) & 0xf;
            let digit = if nibble < 10 {
                b'0' as usize + nibble
            } else {
                b'a' as usize + nibble - 10
            };
            user_put_char(digit);
        }
        user_put_char(b'\n' as usize);
    }
    user_exit();
}

/// Reads fd 0 twice with 4-byte requests, after the kernel-side test has
/// injected 6 bytes, then echoes what it got and prints a verdict.
///
/// Expected: the first READ returns 4 bytes, the second the remaining 2,
/// so `<abcdef>` is echoed and `READ SPLIT OK` printed. Bytes the kernel
/// takes from the ring but cannot fit in the user buffer must not be lost.
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_read_split_probe() {
    let mut buf = core::mem::MaybeUninit::<[u8; 8]>::uninit();
    let buf_ptr = buf.as_mut_ptr().cast::<u8>();
    let buf_addr = buf_ptr as usize;
    let first = user_read(0, buf_addr, 4);
    let second = user_read(0, buf_addr + 4, 4);
    user_put_char(b'<' as usize);
    let got = first.1 + second.1;
    if got <= 8 {
        let _ = user_write(1, buf_addr, got);
    }
    user_put_char(b'>' as usize);
    user_put_char(b'\n' as usize);
    if first == (0, 4) && second == (0, 2) {
        const OK: [u8; 14] = *b"READ SPLIT OK\n";
        let mut i = 0;
        while i < 14 {
            user_put_char(OK[i] as usize);
            i += 1;
        }
    } else {
        const FAIL: [u8; 16] = *b"READ SPLIT FAIL\n";
        let mut i = 0;
        while i < 16 {
            user_put_char(FAIL[i] as usize);
            i += 1;
        }
    }
    user_exit();
}

/// Prints up to four characters packed into one word, lowest byte first,
/// skipping zero bytes. Probes build their verdicts from these so the text
/// travels in registers: a string constant would sit in kernel read-only
/// data, which U-mode cannot read.
#[unsafe(link_section = ".user_text")]
fn user_put_packed(word: usize) {
    let mut shift = 0;
    while shift < 32 {
        let byte = (word >> shift) & 0xff;
        if byte != 0 {
            user_put_char(byte);
        }
        shift += 8;
    }
}

/// Raw CHDIR syscall returning the kernel's error code unchanged
#[unsafe(link_section = ".user_text")]
fn user_chdir(addr: usize, len: usize) -> usize {
    let error: usize;
    unsafe {
        core::arch::asm!(
            "ecall",
            inout("a0") addr => error,
            inout("a1") len => _,
            // The kernel owns a0-a2 on return: a2 comes back zero
            lateout("a2") _,
            in("a7") syscall::CHDIR,
        );
    }
    error
}

/// CHDIR with a path of up to 12 bytes packed into three words, lowest
/// byte first. The words are stored into a buffer on the user stack with
/// volatile writes, so the path is built from immediates: a string
/// constant would sit in kernel read-only data, which U-mode cannot read.
#[unsafe(link_section = ".user_text")]
fn user_chdir_packed(words: (u32, u32, u32), len: usize) -> usize {
    let mut buf = core::mem::MaybeUninit::<[u32; 3]>::uninit();
    let ptr = buf.as_mut_ptr().cast::<u32>();
    unsafe {
        ptr.write_volatile(words.0);
        ptr.add(1).write_volatile(words.1);
        ptr.add(2).write_volatile(words.2);
    }
    user_chdir(ptr as usize, len)
}

/// Exercises the CHDIR syscall from U-mode and prints a verdict for the
/// kernel-side test: `CHDIR OK`, or `CHDIR BAD ` followed by four hex digits
/// with one bit per failed step, then exits.
///
/// The kernel-side test creates the directory `CDTEST` and the file
/// `CDFILE.TXT` in the root first. The probe checks the refusals (bad
/// pointer, empty path, over-long path, missing name, a file, bytes that
/// are not text), then that a successful CHDIR really moves the process:
/// inside `CDTEST` the relative name `CDTEST` no longer resolves, `..`
/// leads back to where it does, and an absolute path works from anywhere.
/// It finishes inside `CDTEST`, so a second run only passes if a new
/// process starts at the root again.
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_chdir_probe() {
    use ease_abi::Error;
    const CDTEST: (u32, u32, u32) = (
        u32::from_le_bytes(*b"CDTE"),
        u32::from_le_bytes(*b"ST\0\0"),
        0,
    );
    const CDFILE_TXT: (u32, u32, u32) = (
        u32::from_le_bytes(*b"CDFI"),
        u32::from_le_bytes(*b"LE.T"),
        u32::from_le_bytes(*b"XT\0\0"),
    );
    const NOSUCH: (u32, u32, u32) = (
        u32::from_le_bytes(*b"NOSU"),
        u32::from_le_bytes(*b"CH\0\0"),
        0,
    );
    const ABS_CDTEST: (u32, u32, u32) = (
        u32::from_le_bytes(*b"/CDT"),
        u32::from_le_bytes(*b"EST\0"),
        0,
    );
    const DOT_DOT: (u32, u32, u32) = (u32::from_le_bytes(*b"..\0\0"), 0, 0);
    const SLASH: (u32, u32, u32) = (u32::from_le_bytes(*b"/\0\0\0"), 0, 0);
    const NOT_TEXT: (u32, u32, u32) = (u32::from_le_bytes([0xff, 0xfe, 0, 0]), 0, 0);

    let mut fail: usize = 0;
    // 0: a path outside the process's memory is refused
    if user_chdir(0x1000, 4) != Error::BadBuffer as usize {
        fail |= 1 << 0;
    }
    // 1: an empty path is refused
    if user_chdir_packed(CDTEST, 0) != Error::InvalidPath as usize {
        fail |= 1 << 1;
    }
    // 2: a path one byte over the limit is refused, not truncated
    if user_chdir_packed(CDTEST, ease_abi::MAX_PATH_TEXT + 1) != Error::InvalidPath as usize {
        fail |= 1 << 2;
    }
    // 3: a name that does not exist
    if user_chdir_packed(NOSUCH, 6) != Error::NotFound as usize {
        fail |= 1 << 3;
    }
    // 4: a file is not a directory
    if user_chdir_packed(CDFILE_TXT, 10) != Error::NotADirectory as usize {
        fail |= 1 << 4;
    }
    // 5: bytes that are not valid text
    if user_chdir_packed(NOT_TEXT, 2) != Error::InvalidPath as usize {
        fail |= 1 << 5;
    }
    // 6: a relative name from the root, where every process starts
    if user_chdir_packed(CDTEST, 6) != 0 {
        fail |= 1 << 6;
    }
    // 7: the same relative name no longer resolves: the process has moved
    if user_chdir_packed(CDTEST, 6) != Error::NotFound as usize {
        fail |= 1 << 7;
    }
    // 8: the parent directory
    if user_chdir_packed(DOT_DOT, 2) != 0 {
        fail |= 1 << 8;
    }
    // 9: back at the root, the relative name resolves again
    if user_chdir_packed(CDTEST, 6) != 0 {
        fail |= 1 << 9;
    }
    // 10: the root by absolute path
    if user_chdir_packed(SLASH, 1) != 0 {
        fail |= 1 << 10;
    }
    // 11: an absolute path; the probe ends inside CDTEST on purpose
    if user_chdir_packed(ABS_CDTEST, 7) != 0 {
        fail |= 1 << 11;
    }
    user_put_char(b'\n' as usize);
    user_put_packed(const { u32::from_le_bytes(*b"CHDI") as usize });
    if fail == 0 {
        user_put_packed(const { u32::from_le_bytes(*b"R OK") as usize });
    } else {
        user_put_packed(const { u32::from_le_bytes(*b"R BA") as usize });
        user_put_packed(const { u32::from_le_bytes(*b"D \0\0") as usize });
        let mut shift = 16;
        while shift > 0 {
            shift -= 4;
            let nibble = (fail >> shift) & 0xf;
            let digit = if nibble < 10 {
                b'0' as usize + nibble
            } else {
                b'a' as usize + nibble - 10
            };
            user_put_char(digit);
        }
    }
    user_put_char(b'\n' as usize);
    user_exit();
}

/// Timed READs on fd 0 with no input queued, then a verdict for the
/// kernel-side test: `READ TIMEOUT OK` or `READ TIMEOUT BAD`, then exits.
///
/// A zero timeout must return at once with nothing read, and a 50 ms
/// timeout must return with nothing read once it has passed. Neither is an
/// error: both come back as (0, 0). A probe that never exits means a timed
/// READ blocked past its timeout.
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_read_timeout_probe() {
    let mut buf = core::mem::MaybeUninit::<[u8; 8]>::uninit();
    let buf_addr = buf.as_mut_ptr().cast::<u8>() as usize;
    // A zero timeout polls and returns nothing
    let polled = user_read_timed(0, buf_addr, 8, 0) == (0, 0);
    // A short timeout expires and returns nothing
    let expired = user_read_timed(0, buf_addr, 8, 50) == (0, 0);
    user_put_char(b'\n' as usize);
    user_put_packed(const { u32::from_le_bytes(*b"READ") as usize });
    user_put_packed(const { u32::from_le_bytes(*b" TIM") as usize });
    user_put_packed(const { u32::from_le_bytes(*b"EOUT") as usize });
    if polled && expired {
        user_put_packed(const { u32::from_le_bytes(*b" OK\n") as usize });
    } else {
        user_put_packed(const { u32::from_le_bytes(*b" BAD") as usize });
        user_put_char(b'\n' as usize);
    }
    user_exit();
}

/// One timed READ on fd 0 with a timeout far longer than the kernel-side
/// test takes to inject a byte: it must return that byte, not wait out the
/// timeout. Prints `READ TIMED INPUT OK` or `READ TIMED INPUT BAD`, then exits.
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_read_timed_input_probe() {
    let mut buf = core::mem::MaybeUninit::<[u8; 8]>::uninit();
    let buf_addr = buf.as_mut_ptr().cast::<u8>() as usize;
    let got_one = user_read_timed(0, buf_addr, 8, 30_000) == (0, 1);
    user_put_char(b'\n' as usize);
    user_put_packed(const { u32::from_le_bytes(*b"READ") as usize });
    user_put_packed(const { u32::from_le_bytes(*b" TIM") as usize });
    user_put_packed(const { u32::from_le_bytes(*b"ED I") as usize });
    user_put_packed(const { u32::from_le_bytes(*b"NPUT") as usize });
    if got_one {
        user_put_packed(const { u32::from_le_bytes(*b" OK\n") as usize });
    } else {
        user_put_packed(const { u32::from_le_bytes(*b" BAD") as usize });
        user_put_char(b'\n' as usize);
    }
    user_exit();
}

/// Prints `PRINT OK` through [`user_put_char`] and exits: a smoke test for
/// the helper every other probe uses to report its verdict, so a broken
/// print path fails here by name rather than as a confusing probe failure.
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_print_probe() {
    // Fixed-size array and index loop only: `.len()` and iterators are
    // calls into core, which U-mode cannot execute
    const MSG: [u8; 9] = *b"PRINT OK\n";
    let mut i = 0;
    while i < 9 {
        user_put_char(MSG[i] as usize);
        i += 1;
    }
    user_exit();
}

/// Raw WRITE syscall returning the kernel's (error, value) pair unchanged
#[unsafe(link_section = ".user_text")]
fn user_write(fd: usize, addr: usize, len: usize) -> (usize, usize) {
    let error: usize;
    let value: usize;
    unsafe {
        core::arch::asm!(
            "ecall",
            inout("a0") fd => error,
            inout("a1") addr => value,
            // The kernel owns a0-a2 on return: a2 comes back zero
            inout("a2") len => _,
            in("a7") syscall::WRITE,
        );
    }
    (error, value)
}

/// Exercises the ALLOC syscall from U-mode and prints a verdict for the
/// kernel-side test: `ALLOC OK` on success, otherwise `ALLOC FAIL 0x<mask>`
/// with one bit per failed step, then exits.
///
/// The refused sizes run first, while the process still has no heap. The
/// in-bounds writes come straight after a successful ALLOC with no switch
/// in between, so they only survive if the syscall re-armed this thread's
/// PMP: without that the first write faults, the process is killed and
/// no verdict is printed.
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_alloc_probe() {
    use ease_abi::{Error, MAX_HEAP_SIZE};
    let mut fail: usize = 0;
    // 0: zero bytes is refused, with a1 and a2 zeroed
    if user_alloc(0) != (Error::HeapSizeNotSupported as usize, 0, 0) {
        fail |= 1 << 0;
    }
    // 1: one byte over the maximum is refused
    if user_alloc(MAX_HEAP_SIZE + 1) != (Error::HeapSizeNotSupported as usize, 0, 0) {
        fail |= 1 << 1;
    }
    // 2: a small request succeeds, rounded up to the 512-byte minimum
    let (error, base, size) = user_alloc(100);
    if error != 0 || base == 0 || size != 512 {
        fail |= 1 << 2;
    }
    // 3: the heap is NAPOT: aligned to its own size
    if size == 0 || base & (size - 1) != 0 {
        fail |= 1 << 3;
    }
    // 4: the first and last bytes are writable and read back
    if fail & (1 << 2) == 0 {
        let first = base as *mut u8;
        let last = (base + size - 1) as *mut u8;
        unsafe {
            core::ptr::write_volatile(first, 0xA5);
            core::ptr::write_volatile(last, 0x5A);
            if core::ptr::read_volatile(first) != 0xA5 || core::ptr::read_volatile(last) != 0x5A {
                fail |= 1 << 4;
            }
        }
    }
    // 5: a second ALLOC is refused: a process gets at most one heap
    if user_alloc(100) != (Error::HeapAlreadyAllocated as usize, 0, 0) {
        fail |= 1 << 5;
    }
    user_put_char(b'\n' as usize);
    if fail == 0 {
        const OK: [u8; 9] = *b"ALLOC OK\n";
        let mut i = 0;
        while i < 9 {
            user_put_char(OK[i] as usize);
            i += 1;
        }
    } else {
        const MSG: [u8; 13] = *b"ALLOC FAIL 0x";
        let mut i = 0;
        while i < 13 {
            user_put_char(MSG[i] as usize);
            i += 1;
        }
        let mut shift = 12;
        while shift > 0 {
            shift -= 4;
            // Computed, not looked up: a table indexed at run time is placed in
            // kernel rodata, which U-mode cannot read
            let nibble = (fail >> shift) & 0xf;
            let digit = if nibble < 10 {
                b'0' as usize + nibble
            } else {
                b'a' as usize + nibble - 10
            };
            user_put_char(digit);
        }
        user_put_char(b'\n' as usize);
    }
    user_exit();
}

/// Takes a 64 KB heap (above the SRAM threshold, so from PSRAM, where the
/// process has no other writable region), writes its last byte, then
/// writes one byte past the end. That write must PMP-fault and kill the
/// process. Surviving it prints `ALLOC OVERRUN SURVIVED`; a failed ALLOC
/// prints `ALLOC OVERRUN SETUP FAIL`; both then exit cleanly.
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_alloc_overrun_probe() {
    let (error, base, size) = user_alloc(64 * 1024);
    if error != 0 || size != 64 * 1024 {
        const MSG: [u8; 25] = *b"ALLOC OVERRUN SETUP FAIL\n";
        let mut i = 0;
        while i < 25 {
            user_put_char(MSG[i] as usize);
            i += 1;
        }
        user_exit();
    }
    unsafe {
        core::ptr::write_volatile((base + size - 1) as *mut u8, 0x5A);
        core::ptr::write_volatile((base + size) as *mut u8, 0x5A);
    }
    const MSG: [u8; 23] = *b"ALLOC OVERRUN SURVIVED\n";
    let mut i = 0;
    while i < 23 {
        user_put_char(MSG[i] as usize);
        i += 1;
    }
    user_exit();
}

/// Raw ALLOC syscall returning the kernel's (error, base, size) unchanged
#[unsafe(link_section = ".user_text")]
fn user_alloc(size: usize) -> (usize, usize, usize) {
    let error: usize;
    let base: usize;
    let actual_size: usize;
    unsafe {
        core::arch::asm!(
            "ecall",
            inout("a0") size => error,
            out("a1") base,
            out("a2") actual_size,
            in("a7") syscall::ALLOC,
        );
    }
    (error, base, actual_size)
}

/// Raw READ syscall with no timeout, returning the kernel's (error, value) pair unchanged
#[unsafe(link_section = ".user_text")]
fn user_read(fd: usize, addr: usize, len: usize) -> (usize, usize) {
    user_read_timed(fd, addr, len, u32::MAX as usize)
}

/// Raw READ syscall with a timeout in milliseconds, returning the kernel's
/// (error, value) pair unchanged
#[unsafe(link_section = ".user_text")]
fn user_read_timed(fd: usize, addr: usize, len: usize, timeout_ms: usize) -> (usize, usize) {
    let error: usize;
    let value: usize;
    unsafe {
        core::arch::asm!(
            "ecall",
            inout("a0") fd => error,
            inout("a1") addr => value,
            // The kernel owns a0-a2 on return: a2 comes back zero
            inout("a2") len => _,
            in("a3") timeout_ms,
            in("a7") syscall::READ,
        );
    }
    (error, value)
}

#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_put_char(b: usize) {
    let buf: [u8; 1] = [b as u8; 1];
    let _value: usize;
    let _error: usize;
    unsafe {
        core::arch::asm!(
            "ecall",
            inout("a0") 1 => _error,
            inout("a1") &buf as *const u8 => _value,
            // The kernel owns a0-a2 on return: a2 comes back zero
            inout("a2") 1 => _,
            in("a7") syscall::WRITE,
        );
    }
}

#[unsafe(no_mangle)]
#[unsafe(naked)]
#[unsafe(link_section = ".user_text")]
pub extern "C" fn user_exit() -> ! {
    naked_asm!(
        "li a7, {exit}",
        "ecall",
        "unimp",
        exit = const syscall::EXIT,
    );
}
