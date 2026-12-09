//! FAT File System

/*
 * Volume Layout
 *
 * In a simple case the entire device is one volume (e.g. QEMU image, USB stick) this is
 * "superfloppy" format. As an example for FAT16:
 *
 *  * Sector 0   Sector 4    Sector 68        Sector 100         Last sector
 * ┌────────────────┬───────────┬────────────────┬──────────────────────┐
 * │ Reserved       │ FAT(s)    │ Root Directory │ Data                 │
 * │                │           │                │                      │
 * │ BPB in first   │ cluster   │ file/dir       │ actual file contents │
 * │ 3 empty sectors│ chain map │ entries        │ stored in clusters   │
 * └────────────────┴───────────┴────────────────┴──────────────────────┘
 *
 * Where the device as partitions (e.g. SD Card) the device has a Master Boot Record and
 * multiple partitions:
 * ┌──────────┬─────────────┬───────────────────────────────────────────────┐
 * │ MBR      │ (alignment  │ Partition 1 = the FAT16 volume                │
 * │ (dev 0)  │  gap)       │ ┌──────────┬────────┬──────────┬────────────┐ │
 * │          │             │ │ Reserved │ FAT(s) │ Root Dir │ Data       │ │
 * │ entry 1: │             │ │ BPB here │        │          │            │ │
 * │ LBA 2048 ──────────────▶ vol 0     │ vol 4  │ vol 68   │ vol 100    │ │
 * └──────────┴─────────────┴─┴──────────┴────────┴──────────┴────────────┘─┘
 *   device
 *   sector :0                 device:2048  :2052    :2116      :2148
 *
 * The QEMU virtio device block size is 512 bytes, all data in or out of storage is in block sizes of bytes.
 *
 * The disk's sector size is chosen as 512 bytes, and all file operations work in sector size blocks.
 *
 * LBA is Logical Block Address: a sector named by a single linear number (0, 1, 2, … up the disk)
 *
 * A cluster is a contigous power-of-two number of sectors, and all file system units of allocation
 * are in clusters. For QEMU the cluster size is chosen as 4 (2 KiB).
 *
 * For an example FAT16 volume:
 *
 * ┌──────────┬──────────────┬─────────────────────┬───────────────────────────────────────┐
 * │  Region  │ Start sector │        Size         │             Contains                  │
 * ├──────────┼──────────────┼─────────────────────┼───────────────────────────────────────┤
 * │ Reserved │ 0            │ 4 sectors           │ Boot sector (BPB) at sector 0         │
 * ├──────────┼──────────────┼─────────────────────┼───────────────────────────────────────┤
 * │ FAT × 2  │ 4            │ 2 × 32 = 64 sectors │ Two copies of the cluster chain table │
 * ├──────────┼──────────────┼─────────────────────┼───────────────────────────────────────┤
 * │ Root dir │ 68           │ 32 sectors          │ 512 directory entries (fixed size)    │
 * ├──────────┼──────────────┼─────────────────────┼───────────────────────────────────────┤
 * │ Data     │ 100          │ rest of disk        │ File contents, stored in clusters     │
 * └──────────┴──────────────┴─────────────────────┴───────────────────────────────────────┘
 *
 *  For an example FAT32 volume:
 *
 * Sector: 0          1          2         3–5       6          7          8         9–31       32
 * ┌────────────┬──────────┬────────────┬────────┬────────────┬──────────┬────────────┬────────┬────────┬────────┐
 * │ Boot       │ FSInfo   │ Boot code  │ unused │ backup     │ backup   │ backup     │ unused │ FAT    │ Data   │
 * │ sector     │          │ spillover  │        │ of 0       │ of 1     │ of 2       │        │        │        │
 * └────────────┴──────────┴────────────┴────────┴────────────┴──────────┴────────────┴────────┴────────┴────────┘
 * └────── the working set ─────────┘└────── copy written at format time ─────────┘
 *
 * Note: The root directory is a file cluster, rather than a designated set of sectors.
 *
 */

use crate::board::virtio::blk;
use crate::drivers::virtio::blk::{BlkError, read_block};

mod blockcache;
mod bpb;
mod dir;
mod fat;
#[allow(dead_code)]
pub(crate) mod file;
mod mbr;
pub(crate) mod volume;

#[cfg(all(test, target_os = "none", feature = "bench"))]
mod bench;

use bpb::{Bpb, BpbError};
use dir::FileInfo;
use fat::FatChainClusterError;
pub(crate) use file::FileHandle;
use mbr::{Mbr, MbrError};
pub(crate) use volume::DirCursor;

const BOOT_SECTOR: u32 = 0;
const BOOT_SECTOR_SIG: [u8; 2] = [0x55, 0xAA];
const SECTOR_SIZE: usize = 512;

const _: () = assert!(SECTOR_SIZE == blk::BLOCK_SIZE);

#[derive(Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum Error {
    Bpb(BpbError),
    Device(BlkError),
    Mbr(MbrError),
    FatChain(FatChainClusterError),
    AlreadyExists,
    CorruptFatChain,
    DirectoryInsteadOfFile,
    DirectoryInvalid,
    DirectoryIsCurrent,
    DirectoryNotEmpty,
    DirFull,
    DirectoryEntryNotInUse,
    DirNameHasExtension,
    DiskFull,
    DuplicateDirName,
    FileInUse,
    FileNotOpen,
    NotFound,
    NotADirectory,
    OpenForWriteButReadAccess,
    OpeningForWriteButAlreadyOpen,
    OpeningForReadButWriteInProgress,
    FileInsteadOfDirectory,
    FileSizeMismatch,
    FreeSectorFound,
    /// The name is non-ASCII, more than 8 chars for the name or more than 3 chars for the extension
    InvalidName,
    ReadPastEndOfFile,
    SeekPastFileEnd,
    TooManyOpenFiles,
    UnknownFormat,
    VolumeExceedsPartition,
}

impl From<BlkError> for Error {
    fn from(e: BlkError) -> Self {
        Error::Device(e)
    }
}

impl From<BpbError> for Error {
    fn from(e: BpbError) -> Self {
        Error::Bpb(e)
    }
}

impl From<MbrError> for Error {
    fn from(e: MbrError) -> Self {
        Error::Mbr(e)
    }
}

impl From<FatChainClusterError> for Error {
    fn from(e: FatChainClusterError) -> Self {
        Error::FatChain(e)
    }
}

#[derive(Debug)]
#[expect(dead_code)]
pub(crate) enum MountError {
    Fs(Error),
    UnsupportedVolumeType,
}

impl From<Error> for MountError {
    fn from(e: Error) -> Self {
        MountError::Fs(e)
    }
}

/// Volume types supported by EASE.
#[derive(PartialEq, Eq, Debug, Clone, Copy)]
pub(crate) enum VolumeType {
    /// FAT16 volumes. The enum holds the root directory start sector and root directory number of sectors
    Fat16((u32, u32)),
    /// FAT32 volumes. The enum holds the root directory file first cluster
    Fat32(u32),
}

/// A directory in the file system
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dir {
    /// Root directory details are held in VolumeType
    Root,
    /// Sub-directories are held in files. This enum holds the files' first cluster
    SubDir(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Location {
    sector: u32,
    offset: usize,
}

pub(crate) fn init() -> Result<VolumeType, MountError> {
    let (lba, bpb) = mount()?;
    if matches!(bpb.volume_type, VolumeType::Fat16(_)) {
        volume::fat_init(lba, bpb);
        return Ok(VolumeType::Fat16((0, 0)));
    }
    if matches!(bpb.volume_type, VolumeType::Fat32(_)) {
        volume::fat_init(lba, bpb);
        return Ok(VolumeType::Fat32(0));
    }
    Err(MountError::UnsupportedVolumeType)
}

/// Attempt to mount the volume
///
/// Returns the LBA and the BPB on success
fn mount() -> Result<(u32, Bpb), Error> {
    let mut buf = [0u8; blk::BLOCK_SIZE];
    read_block(BOOT_SECTOR, &mut buf)?;
    // First try to read sector 0 as a BPB, then as MBR
    match Bpb::parse(&buf) {
        Ok(bpb) => Ok((0, bpb)),
        Err(_) => match Mbr::parse(&buf) {
            Ok(mbr) => {
                // Parse the MBR to get the first valid partition (which is all we support)
                let (lba, sector_count) = mbr.find_partition()?;
                // Read the BPB at this location
                read_block(lba, &mut buf)?;
                let bpb = Bpb::parse(&buf)?;
                // Make sure that the partition size and volume size fit
                if sector_count < bpb.total_sectors {
                    return Err(Error::VolumeExceedsPartition);
                }
                Ok((lba, bpb))
            }
            Err(_) => Err(Error::UnknownFormat),
        },
    }
}
