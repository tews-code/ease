//! System Calls
//!
//! Shared system call definitions and syscall error codes.
//!
//! We take inspiration from the RISCV SBI approach on syscall responses:
//!  `a0` holds 0 on success or a syscall error code on failure
//!  `a1` holds the value on success or zero on error
//!  `a2` additionally holds a return value on success or zero on error for some calls.
//!
//! Also holds
//! - Error codes
//! - File descriptor common values
//! - the maximum heap size
//! - common ASCII codes

#![no_std]

use core::ops::BitOr;
use core::ops::Range;

pub mod syscall {
    /// Exit the user process, exiting all threads and releasing all resources
    pub const EXIT: usize = 0;
    /// Read from the given file descriptor
    pub const READ: usize = 1;
    /// Write to the given file descriptor
    pub const WRITE: usize = 2;
    /// Request memory from the kernel for the entire process; must only be called once before the first allocation.
    /// The kernel allocator will round up to a suitable region and return the base address in `a1` and the region size in `a2`.
    pub const ALLOC: usize = 3;
    /// Change directory
    pub const CHDIR: usize = 4;
    /// Open a file
    pub const OPEN: usize = 5;
    /// Close a file
    pub const CLOSE: usize = 6;
    /// Read directory entries
    pub const READDIR: usize = 7;

    // Test-only syscalls live at 100+ so real syscall growth never
    // collides. The kernel only wires them up in test builds; a
    // production program issuing one gets the unknown-syscall panic.
    pub const TEST_MUTEX_BLOCK: usize = 100;
}

/// Syscall error codes
#[repr(usize)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    // Skip 0 as it indicates success
    /// Item not found
    NotFound = 1,
    /// Buffer is invalid, for example outside of the process memory range
    BadBuffer = 2,
    /// File descriptor is invalid
    BadFd = 3,
    /// Attempt to write but zero bytes written; Produced by `ulib` not kernel.
    WriteZero = 4,
    /// Syscall refused
    Interrupted = 5,
    /// The process already has a heap (second call)
    HeapAlreadyAllocated = 6,
    /// The requested size is zero or over the maximum
    HeapSizeNotSupported = 7,
    /// Not enough memory to satisfy the heap request
    NotEnoughHeapMemory = 8,
    /// An object already exists
    AlreadyExists = 9,
    /// A general file system error
    FileSystemError = 10,
    /// A directory was given when a file was expected
    DirectoryInsteadOfFile = 11,
    /// The given directory is not valid
    DirectoryInvalid = 12,
    /// The change could not be made as the directory is the current working directory
    DirectoryIsCurrent = 13,
    /// The directory is not empty
    DirectoryNotEmpty = 14,
    /// The directory is full
    DirFull = 15,
    /// The directory name is invalid as it has an extension
    DirNameHasExtension = 16,
    /// The disk is full
    DiskFull = 17,
    /// The file is in use already
    FileInUse = 18,
    /// The given name is not a directory
    NotADirectory = 19,
    /// The name is invalid
    InvalidName = 20,
    /// There are too many open files for this process. See [MAX_OPEN_FILES].
    TooManyOpenFiles = 21,
    /// Invalid file access bits combination
    InvalidFileAccess = 22,
    /// Invalid path
    InvalidPath = 23,
    /// Not supported - the request is valid but not yet implemented
    NotSupported = 24,
    /// The file has already been opened by another thread with exclusive access
    FileIsBusy = 25,
    /// An attempt to decode a sequence of bytes has failed
    CouldNotDecodeBytes = 26,
}

/// Convert an error number into the Error enum.
///
/// If the error is successfully mapped, returns `Ok` holding the error variant.
/// If the error is not mapped, returns `Err` holding the unmapped value.
impl TryFrom<usize> for Error {
    type Error = usize; // when decoding fails, hand back the raw number so it can be printed
    fn try_from(value: usize) -> Result<Self, Self::Error> {
        match value {
            v if v == Error::NotFound as usize => Ok(Error::NotFound),
            v if v == Error::BadBuffer as usize => Ok(Error::BadBuffer),
            v if v == Error::BadFd as usize => Ok(Error::BadFd),
            v if v == Error::WriteZero as usize => Ok(Error::WriteZero),
            v if v == Error::Interrupted as usize => Ok(Error::Interrupted),
            v if v == Error::HeapAlreadyAllocated as usize => Ok(Error::HeapAlreadyAllocated),
            v if v == Error::HeapSizeNotSupported as usize => Ok(Error::HeapSizeNotSupported),
            v if v == Error::NotEnoughHeapMemory as usize => Ok(Error::NotEnoughHeapMemory),
            v if v == Error::AlreadyExists as usize => Ok(Error::AlreadyExists),
            v if v == Error::FileSystemError as usize => Ok(Error::FileSystemError),
            v if v == Error::DirectoryInsteadOfFile as usize => Ok(Error::DirectoryInsteadOfFile),
            v if v == Error::DirectoryInvalid as usize => Ok(Error::DirectoryInvalid),
            v if v == Error::DirectoryIsCurrent as usize => Ok(Error::DirectoryIsCurrent),
            v if v == Error::DirectoryNotEmpty as usize => Ok(Error::DirectoryNotEmpty),
            v if v == Error::DirFull as usize => Ok(Error::DirFull),
            v if v == Error::DirNameHasExtension as usize => Ok(Error::DirNameHasExtension),
            v if v == Error::DiskFull as usize => Ok(Error::DiskFull),
            v if v == Error::FileInUse as usize => Ok(Error::FileInUse),
            v if v == Error::NotADirectory as usize => Ok(Error::NotADirectory),
            v if v == Error::InvalidName as usize => Ok(Error::InvalidName),
            v if v == Error::TooManyOpenFiles as usize => Ok(Error::TooManyOpenFiles),
            v if v == Error::InvalidFileAccess as usize => Ok(Error::InvalidFileAccess),
            v if v == Error::InvalidPath as usize => Ok(Error::InvalidPath),
            v if v == Error::NotSupported as usize => Ok(Error::NotSupported),
            v if v == Error::FileIsBusy as usize => Ok(Error::FileIsBusy),
            v if v == Error::CouldNotDecodeBytes as usize => Ok(Error::CouldNotDecodeBytes),
            _ => Err(value),
        }
    }
}
/// Convert an Error into a number.
impl From<Error> for usize {
    fn from(value: Error) -> Self {
        value as usize
    }
}

/// A user program can request at most this much heap memory
pub const MAX_HEAP_SIZE: usize = 4 * 1024 * 1024;

/// A user program can open at most this many files concurrently
pub const MAX_OPEN_FILES: usize = 8;

/// A user program directory path has at most this number of characters (bytes)
pub const MAX_PATH_TEXT: usize = 128;

/// ASCII chars that are used for console and serial control
pub mod ascii {
    pub const BELL: u8 = 0x07;
    pub const BS: u8 = 0x08;
    pub const TAB: u8 = 0x09;
    pub const LF: u8 = 0x0A;
    pub const FF: u8 = 0x0C;
    pub const CR: u8 = 0x0D;
    pub const DEL: u8 = 0x7F;
    pub const ESC: u8 = 0x1B;
}

/// Standard file descriptor values
pub mod fds {
    pub const STDIN: usize = 0;
    pub const STDOUT: usize = 1;
    pub const STDERR: usize = 2;
}

/// Access types
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileAccess(usize);

impl FileAccess {
    /// Read file access
    pub const READ: Self = Self(1 << 0);
    /// Write file access
    pub const WRITE: Self = Self(1 << 1);
    /// Ability to create a file, must be combined with WRITE access
    pub const CREATE: Self = Self(1 << 2);
    /// Append a file, must be combined with WRITE access
    pub const APPEND: Self = Self(1 << 3);
    /// Truncate a file, must be combined with WRITE access
    pub const TRUNCATE: Self = Self(1 << 4);
    /// Open a directory to read the entries. It must not be combined with any other flags.
    pub const READ_DIR: Self = Self(1 << 5);

    // Masks
    /// All valid bits
    const ALL: usize = Self::READ.0
        | Self::WRITE.0
        | Self::CREATE.0
        | Self::APPEND.0
        | Self::TRUNCATE.0
        | Self::READ_DIR.0;
    /// READ or WRITE bit set, or a READ_DIR
    const READ_OR_WRITE_OR_READ_DIR: usize = Self::READ.0 | Self::WRITE.0 | Self::READ_DIR.0;
    /// Flags that need an underlying WRITE
    const FLAGS_NEEDING_WRITE: usize = Self::CREATE.0 | Self::APPEND.0 | Self::TRUNCATE.0;

    /// Get the bits as a raw usize
    pub fn raw(&self) -> usize {
        self.0
    }

    /// Check if the FileAccess contains the given flag
    pub fn contains(&self, flag: FileAccess) -> bool {
        self.0 & flag.0 == flag.0
    }
}

impl TryFrom<usize> for FileAccess {
    type Error = Error;

    fn try_from(value: usize) -> Result<Self, Self::Error> {
        // Check the bits are valid
        if value & !Self::ALL != 0 {
            return Err(Error::InvalidFileAccess);
        };
        // Check that the bits include read, write or read directory
        if value & Self::READ_OR_WRITE_OR_READ_DIR == 0 {
            return Err(Error::InvalidFileAccess);
        }
        // Check that READ_DIR is on its own
        if value & Self::READ_DIR.0 != 0 && value != Self::READ_DIR.0 {
            return Err(Error::InvalidFileAccess);
        }
        // Check if the flags are attached to a WRITE
        if value & Self::FLAGS_NEEDING_WRITE != 0 && value & Self::WRITE.0 == 0 {
            return Err(Error::InvalidFileAccess);
        }
        Ok(Self(value))
    }
}

impl BitOr for FileAccess {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

/// Maximum size of a directory entry name in bytes. For FAT32 this _includes_ the dot, e.g. "FILE.TXT" is 8 bytes.
const DIR_ENTRY_NAME_BYTES_MAX: usize = 12;

/// Type to hold a file or directory name in bytes with a length
#[derive(Debug, PartialEq, Eq)]
pub struct Name {
    name: [u8; DIR_ENTRY_NAME_BYTES_MAX],
    len: usize,
}

impl Name {
    /// Create a new name from a &str
    ///
    /// Returns the `Name` if successful, or an [Error::InvalidName] if the
    /// name is zero sized or too long.
    pub fn new(name: &str) -> Result<Self, Error> {
        if name.is_empty() || name.len() > DIR_ENTRY_NAME_BYTES_MAX {
            return Err(Error::InvalidName);
        }
        let mut name_array = [0u8; DIR_ENTRY_NAME_BYTES_MAX];
        name_array[..name.len()].copy_from_slice(name.as_bytes());
        Ok(Self {
            name: name_array,
            len: name.len(),
        })
    }

    /// Get a name as a &str
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.name[..self.len])
            .expect("should only store names that are valid utf8")
    }
}

/// Kinds of entries in a directory
pub enum DirEntry {
    File { name: Name, size: u32 },
    Directory { name: Name },
}

impl DirEntry {
    /// Byte offset for the entry type
    const TYPE: usize = 0;
    /// Byte offset range of the name
    const NAME: Range<usize> = Self::TYPE + 1..Self::TYPE + 1 + DIR_ENTRY_NAME_BYTES_MAX;
    /// Byte offset of the name length in bytes
    const NAME_LEN: usize = Self::NAME.end;
    /// Byte offset of the file size
    const SIZE: Range<usize> = Self::NAME_LEN + 1..Self::NAME_LEN + 5;
    /// The number of bytes in the encoded byte stream
    const DIR_ENTRY_BYTES_LEN: usize = Self::SIZE.end;

    /// Get the Name from either variant
    pub fn name(&self) -> &Name {
        match self {
            Self::File { name, .. } | Self::Directory { name } => name,
        }
    }

    /// Encode the directory entry as a byte slice
    pub fn encode(&self) -> [u8; Self::DIR_ENTRY_BYTES_LEN] {
        let mut buf = [0u8; Self::DIR_ENTRY_BYTES_LEN];
        let name = self.name().as_str();
        let len = name.len();
        buf[Self::NAME.start..Self::NAME.start + len].copy_from_slice(name.as_bytes());
        buf[Self::NAME_LEN] = len as u8; // Cannot truncate as we don't allow names as long as 255 bytes
        match self {
            Self::File { size, .. } => {
                buf[Self::TYPE] = b'f';
                buf[Self::SIZE].copy_from_slice(&size.to_le_bytes());
                buf
            }
            Self::Directory { .. } => {
                buf[Self::TYPE] = b'd';
                buf
            }
        }
    }

    /// Decode bytes into a directory entry
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() != Self::DIR_ENTRY_BYTES_LEN {
            return Err(Error::CouldNotDecodeBytes);
        }
        let len = bytes[Self::NAME_LEN] as usize;
        if len > DIR_ENTRY_NAME_BYTES_MAX || len == 0 {
            return Err(Error::CouldNotDecodeBytes);
        }
        // Convert the bytes to a &str
        let Ok(name) = str::from_utf8(&bytes[Self::NAME.start..Self::NAME.start + len]) else {
            return Err(Error::CouldNotDecodeBytes);
        };
        // Convert the &str to a Name
        let name = Name::new(name).map_err(|_| Error::CouldNotDecodeBytes)?;
        match bytes[Self::TYPE] {
            b'f' => {
                let size_bytes = bytes[Self::SIZE]
                    .try_into()
                    .expect("size is four bytes for u32");
                let size = u32::from_le_bytes(size_bytes);
                Ok(Self::File { name, size })
            }
            b'd' => Ok(Self::Directory { name }),
            _ => Err(Error::CouldNotDecodeBytes),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: FileAccess = FileAccess::READ;
    const W: FileAccess = FileAccess::WRITE;
    const C: FileAccess = FileAccess::CREATE;
    const A: FileAccess = FileAccess::APPEND;
    const T: FileAccess = FileAccess::TRUNCATE;
    const D: FileAccess = FileAccess::READ_DIR;

    fn accepted(access: FileAccess) -> bool {
        FileAccess::try_from(access.raw()) == Ok(access)
    }

    fn refused(raw: usize) -> bool {
        FileAccess::try_from(raw) == Err(Error::InvalidFileAccess)
    }

    #[test]
    fn each_constant_is_one_distinct_bit() {
        let all = [R, W, C, A, T, D];
        for (i, a) in all.iter().enumerate() {
            assert_eq!(a.raw().count_ones(), 1, "constant {i} is not a single bit");
            for b in &all[i + 1..] {
                assert_ne!(a.raw(), b.raw());
            }
        }
    }

    #[test]
    fn bitor_combines_and_raw_round_trips() {
        let rw = R | W;
        assert_eq!(rw.raw(), R.raw() | W.raw());
        assert_eq!(FileAccess::try_from(rw.raw()), Ok(rw));
        // Joining a flag with itself changes nothing
        assert_eq!(R | R, R);
    }

    #[test]
    fn plain_access_is_accepted() {
        assert!(accepted(R), "read");
        assert!(accepted(W), "write");
        assert!(accepted(R | W), "read and write");
    }

    #[test]
    fn flags_with_write_are_accepted() {
        assert!(accepted(W | C), "write, create");
        assert!(accepted(W | A), "write, append");
        assert!(accepted(W | T), "write, truncate");
        assert!(accepted(W | C | T), "save: write, create, truncate");
        assert!(accepted(W | C | A), "log: write, create, append");
        assert!(accepted(R | W | C), "read, write, create");
        assert!(accepted(R | W | C | A | T), "everything");
    }

    #[test]
    fn no_access_at_all_is_refused() {
        assert!(refused(0), "zero");
    }

    #[test]
    fn flags_without_write_are_refused() {
        // A flag alone: neither read nor write
        assert!(refused(C.raw()), "create alone");
        assert!(refused(A.raw()), "append alone");
        assert!(refused(T.raw()), "truncate alone");
        // A flag with read only: still no write
        assert!(refused((R | C).raw()), "read, create");
        assert!(refused((R | A).raw()), "read, append");
        assert!(refused((R | T).raw()), "read, truncate");
        assert!(refused((R | C | A | T).raw()), "read and every flag");
    }

    #[test]
    fn unknown_bits_are_refused() {
        // The first bit past the known ones, alone and with valid access
        let unknown = 1 << 6;
        assert_eq!(
            unknown & FileAccess::ALL,
            0,
            "bit 6 has become a known flag"
        );
        assert!(refused(unknown));
        assert!(refused(unknown | R.raw()));
        assert!(refused(unknown | (R | W).raw()));
        assert!(refused(1 << (usize::BITS - 1)), "top bit");
        assert!(refused(usize::MAX), "every bit");
    }

    #[test]
    fn read_dir_alone_is_accepted() {
        assert!(accepted(D));
    }

    #[test]
    fn read_dir_with_anything_else_is_refused() {
        // A directory is only listed: no other bit has a meaning with it
        assert!(refused((D | R).raw()), "read");
        assert!(refused((D | W).raw()), "write");
        assert!(refused((D | R | W).raw()), "read and write");
        assert!(refused((D | C).raw()), "create");
        assert!(refused((D | A).raw()), "append");
        assert!(refused((D | T).raw()), "truncate");
        assert!(refused((D | W | C).raw()), "write, create");
        assert!(refused((D | R | W | C | A | T).raw()), "everything");
    }

    #[test]
    fn every_six_bit_value_follows_the_rules() {
        // Exhaustive over the known bits, against the rules stated plainly:
        // read-dir stands alone; otherwise at least one of read/write, and
        // any flag needs write.
        for raw in 0..(1usize << 6) {
            let read = raw & R.raw() != 0;
            let write = raw & W.raw() != 0;
            let flag = raw & (C.raw() | A.raw() | T.raw()) != 0;
            let dir = raw & D.raw() != 0;
            let valid = if dir {
                raw == D.raw()
            } else {
                (read || write) && (!flag || write)
            };
            assert_eq!(
                FileAccess::try_from(raw).is_ok(),
                valid,
                "raw {raw:#08b}: read={read} write={write} flag={flag} dir={dir}"
            );
        }
    }

    #[test]
    fn contains_means_all_the_bits_not_any() {
        let rw = R | W;
        assert!(rw.contains(R));
        assert!(rw.contains(W));
        assert!(rw.contains(rw));
        assert!(!rw.contains(C));
        // Read alone has one of the two bits of read-write, not both
        assert!(!R.contains(rw), "read does not contain read-and-write");
        assert!(!(W | C).contains(W | T), "shares write, lacks truncate");
        assert!((W | C | T).contains(W | T));
    }

    // ----- Name -----

    #[test]
    fn name_keeps_the_text_it_was_given() {
        assert_eq!(Name::new("A").unwrap().as_str(), "A");
        assert_eq!(Name::new("FILE.TXT").unwrap().as_str(), "FILE.TXT");
        // The longest 8.3 name fills the storage exactly
        assert_eq!(Name::new("LONGNAME.TXT").unwrap().as_str(), "LONGNAME.TXT");
    }

    #[test]
    fn name_refuses_empty_and_too_long() {
        assert_eq!(Name::new(""), Err(Error::InvalidName));
        assert_eq!(Name::new("LONGNAME1.TXT"), Err(Error::InvalidName));
    }

    #[test]
    fn name_length_limit_counts_bytes_not_characters() {
        // Six characters of two bytes each: exactly 12 bytes, accepted
        assert_eq!(Name::new("éééééé").unwrap().as_str(), "éééééé");
        // Seven characters, 14 bytes: refused although under 12 characters
        assert_eq!(Name::new("ééééééé"), Err(Error::InvalidName));
    }

    // ----- DirEntry -----
    //
    // The record on the wire, 18 bytes:
    //   0        type, b'f' or b'd'
    //   1..13    name, padded with zeros
    //   13       length of the name in bytes
    //   14..18   file size, little-endian (zero for a directory)

    fn file(name: &str, size: u32) -> DirEntry {
        DirEntry::File {
            name: Name::new(name).unwrap(),
            size,
        }
    }

    fn directory(name: &str) -> DirEntry {
        DirEntry::Directory {
            name: Name::new(name).unwrap(),
        }
    }

    /// A valid encoded file entry to damage in the refusal tests
    fn valid_record() -> [u8; 18] {
        *b"fFILE.TXT\0\0\0\0\x08\x04\x03\x02\x01"
    }

    fn refused_record(bytes: &[u8]) -> bool {
        matches!(DirEntry::decode(bytes), Err(Error::CouldNotDecodeBytes))
    }

    #[test]
    fn the_record_is_18_bytes_whatever_the_machine() {
        // The size must come from the layout above, not from how the
        // compiler lays out DirEntry in memory: that differs between the
        // host (64-bit) and the target (32-bit).
        assert_eq!(file("A", 0).encode().len(), 18);
    }

    #[test]
    fn a_file_encodes_to_the_documented_bytes() {
        let bytes = file("FILE.TXT", 0x0102_0304).encode();
        assert_eq!(&bytes[..], &valid_record()[..]);
    }

    #[test]
    fn a_directory_encodes_to_the_documented_bytes() {
        let bytes = directory("DOCS").encode();
        assert_eq!(&bytes[..], b"dDOCS\0\0\0\0\0\0\0\0\x04\0\0\0\0");
    }

    #[test]
    fn a_file_survives_encode_then_decode() {
        for (name, size) in [("A", 0), ("FILE.TXT", 1234), ("LONGNAME.TXT", u32::MAX)] {
            let decoded = DirEntry::decode(&file(name, size).encode()).unwrap();
            let DirEntry::File {
                name: got_name,
                size: got_size,
            } = decoded
            else {
                panic!("{name}: decoded as a directory");
            };
            assert_eq!(got_name.as_str(), name);
            assert_eq!(got_size, size, "{name}");
        }
    }

    #[test]
    fn a_directory_survives_encode_then_decode() {
        for name in ["D", "DOCS", "LONGNAME.DIR"] {
            let decoded = DirEntry::decode(&directory(name).encode()).unwrap();
            let DirEntry::Directory { name: got_name } = decoded else {
                panic!("{name}: decoded as a file");
            };
            assert_eq!(got_name.as_str(), name);
        }
    }

    #[test]
    fn the_valid_record_decodes() {
        // Guards the refusal tests below: each damages this record in one
        // place, so it has to be accepted when left alone.
        let DirEntry::File { name, size } = DirEntry::decode(&valid_record()).unwrap() else {
            panic!("decoded as a directory");
        };
        assert_eq!(name.as_str(), "FILE.TXT");
        assert_eq!(size, 0x0102_0304);
    }

    #[test]
    fn decode_refuses_the_wrong_number_of_bytes() {
        let record = valid_record();
        assert!(refused_record(&[]), "empty");
        assert!(refused_record(&record[..17]), "one byte short");
        let mut long = [0u8; 19];
        long[..18].copy_from_slice(&record);
        assert!(refused_record(&long), "one byte long");
    }

    #[test]
    fn decode_refuses_an_unknown_type() {
        let mut record = valid_record();
        record[0] = b'x';
        assert!(refused_record(&record));
    }

    #[test]
    fn decode_refuses_a_name_length_past_the_storage() {
        let mut record = valid_record();
        record[13] = 13;
        assert!(refused_record(&record), "13");
        record[13] = 255;
        assert!(refused_record(&record), "255");
    }

    #[test]
    fn decode_refuses_an_empty_name() {
        let mut record = valid_record();
        record[13] = 0;
        assert!(refused_record(&record));
    }

    #[test]
    fn decode_refuses_a_name_that_is_not_text() {
        let mut record = valid_record();
        record[1] = 0xFF; // never valid in UTF-8
        assert!(refused_record(&record), "invalid byte");
        // A length that cuts a two-byte character in half
        let mut record = valid_record();
        record[1..3].copy_from_slice("é".as_bytes());
        record[13] = 1;
        assert!(refused_record(&record), "half a character");
    }
}
