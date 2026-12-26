//! The installer is one file: this program, and behind it Dust itself, made small by Windows' own compression.
//! A signature of Windows may follow behind that. Without what is behind it, the same program is the uninstaller.

use browser_core::words::tr;
use std::{fs, io, path::Path};
use windows::Win32::Storage::Compression::{COMPRESS_ALGORITHM_LZMS, COMPRESSOR_HANDLE, CloseCompressor, CloseDecompressor, Compress, CreateCompressor, CreateDecompressor, DECOMPRESSOR_HANDLE, Decompress};

const MARK: &[u8; 8] = b"DustPack";
/// At the very end: how long Dust is, how long it is when small, a sum of all its bytes, and the mark.
const TAIL: usize = 32;
const LARGEST: u64 = 1 << 30;

/// FNV-1a. It finds a damaged download; it is no protection against somebody who changes the file on purpose.
fn sum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |sum, b| (sum ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3))
}

fn damaged() -> io::Error {
    io::Error::other(tr("This installer is damaged. Download it again."))
}

/// Where the program's own bytes end: before Windows' signature, if there is one. It is always the last thing in a file.
fn signed_at(start: &[u8], whole: u64) -> Option<u64> {
    let number = |at: usize| Some(u32::from_le_bytes(start.get(at..at + 4)?.try_into().ok()?));
    let header = number(0x3C).filter(|_| start.starts_with(b"MZ"))? as usize;
    let optional = header + 24;
    if start.get(header..header + 4)? != b"PE\0\0" {
        return None;
    }
    let wide = start.get(optional..optional + 2)? == [0x0B, 0x02];
    // The fifth entry of the list of tables.
    let entry = optional + if wide { 112 } else { 96 } + 4 * 8;
    let (from, size) = (u64::from(number(entry)?), u64::from(number(entry + 4)?));
    (from > 0 && size > 0 && from + size <= whole).then_some(from)
}

fn signed_from(file: &[u8]) -> Option<usize> {
    signed_at(file, file.len() as u64).map(|at| at as usize)
}

/// The same file without a signature, and without the few zeros that signing puts before one.
fn plain(file: &[u8]) -> &[u8] {
    let Some(from) = signed_from(file) else { return file };
    let file = &file[..from];
    (0..8).filter_map(|zeros| file.len().checked_sub(zeros)).map(|end| &file[..end]).find(|f| f.ends_with(MARK)).unwrap_or(file)
}

fn split(file: &[u8]) -> Option<(&[u8], &[u8], usize, u64)> {
    let file = plain(file);
    let (body, tail) = file.split_at_checked(file.len().checked_sub(TAIL)?)?;
    let number = |at: usize| u64::from_le_bytes(tail[at..at + 8].try_into().unwrap_or_default());
    if &tail[24..] != MARK || number(0) > LARGEST {
        return None;
    }
    let (own, small) = body.split_at_checked(body.len().checked_sub(usize::try_from(number(8)).ok()?)?)?;
    Some((own, small, number(0) as usize, number(16)))
}

/// The uninstaller, and Dust. Both are packed together, each with its length, so that each can have a signature of its own.
pub fn open() -> io::Result<(Vec<u8>, Vec<u8>)> {
    let file = fs::read(std::env::current_exe()?)?;
    let (_, small, size, expected) = split(&file).ok_or_else(damaged)?;
    let mut program = vec![0; size];
    let mut handle = DECOMPRESSOR_HANDLE::default();
    unsafe {
        CreateDecompressor(COMPRESS_ALGORITHM_LZMS, None, &mut handle).map_err(io::Error::other)?;
        let done = Decompress(handle, Some(small.as_ptr().cast()), small.len(), Some(program.as_mut_ptr().cast()), size, None);
        let _ = CloseDecompressor(handle);
        done.map_err(|_| damaged())?;
    }
    if sum(&program) != expected {
        return Err(damaged());
    }
    let first = program.split_first_chunk::<8>().and_then(|(size, rest)| rest.split_at_checked(usize::try_from(u64::from_le_bytes(*size)).ok()?));
    first.map(|(own, dust)| (own.to_vec(), dust.to_vec())).ok_or_else(damaged)
}

/// Whether there is a Dust in this file at all.
pub fn is_full() -> bool {
    let whole = || -> io::Result<bool> {
        use std::io::{Read, Seek, SeekFrom};
        let mut file = fs::File::open(std::env::current_exe()?)?;
        let mut start = vec![0; 4096];
        let read = file.read(&mut start)?;
        let whole = file.metadata()?.len();
        // The list of tables is in the first bytes; the check that the signature fits needs the size only.
        let from = signed_at(&start[..read], whole).unwrap_or(whole);
        file.seek(SeekFrom::Start(from.saturating_sub(16)))?;
        let mut end = Vec::new();
        file.take(16).read_to_end(&mut end)?;
        Ok(end.windows(8).any(|w| w == MARK))
    };
    whole().unwrap_or(false)
}

/// Makes the installer. The uninstaller in it is this program too, or a signed copy of it.
pub fn make(program: &Path, to: &Path, uninstaller: Option<&Path>) -> io::Result<()> {
    let own = fs::read(std::env::current_exe()?)?;
    let own = split(&own).map_or(&own[..], |(own, ..)| own);
    if signed_from(own).is_some() {
        return Err(io::Error::other("this program is signed already; sign the finished installer instead"));
    }
    let last = uninstaller.map(fs::read).transpose()?;
    let last = last.as_deref().unwrap_or(own);
    let program = [&(last.len() as u64).to_le_bytes()[..], last, &fs::read(program)?].concat();
    let mut small = vec![0; program.len() + 65_536];
    let (mut handle, mut size) = (COMPRESSOR_HANDLE::default(), 0);
    unsafe {
        CreateCompressor(COMPRESS_ALGORITHM_LZMS, None, &mut handle).map_err(io::Error::other)?;
        let done = Compress(handle, Some(program.as_ptr().cast()), program.len(), Some(small.as_mut_ptr().cast()), small.len(), &mut size);
        let _ = CloseCompressor(handle);
        done.map_err(io::Error::other)?;
    }
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(to, [own, &small[..size], &(program.len() as u64).to_le_bytes(), &(size as u64).to_le_bytes(), &sum(&program).to_le_bytes(), MARK].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signature_behind_everything_changes_nothing() {
        let tail = |file: &mut Vec<u8>| { file.extend(10u64.to_le_bytes()); file.extend(4u64.to_le_bytes()); file.extend(0u64.to_le_bytes()); file.extend(MARK); };
        let mut file = vec![0u8; 512];
        file[..2].copy_from_slice(b"MZ");
        file[0x3C] = 0x80;
        file[0x80..0x84].copy_from_slice(b"PE\0\0");
        file[0x98..0x9A].copy_from_slice(&[0x0B, 0x02]);
        file.extend([1, 2, 3, 4]);
        tail(&mut file);
        assert_eq!(split(&file).map(|(own, small, ..)| (own.len(), small.to_vec())), Some((512, vec![1, 2, 3, 4])));
        file.extend([0; 4]); // up to eight bytes
        let from = file.len() as u32;
        file.extend([9; 40]);
        let entry = 0x98 + 112 + 32;
        file[entry..entry + 4].copy_from_slice(&from.to_le_bytes());
        file[entry + 4..entry + 8].copy_from_slice(&40u32.to_le_bytes());
        assert_eq!(split(&file).map(|(own, small, ..)| (own.len(), small.to_vec())), Some((512, vec![1, 2, 3, 4])));
        assert_eq!(signed_at(&file[..400], file.len() as u64), Some(u64::from(from)));
        assert_eq!(signed_at(&file[..400], 100), None);
    }

    #[test]
    fn a_file_without_dust_or_with_nonsense_in_it_is_not_opened() {
        assert!(split(b"").is_none());
        assert!(split(&[7; 100]).is_none());
        let mut lying = vec![0; 40];
        lying.extend(10u64.to_le_bytes());
        lying.extend(500u64.to_le_bytes()); // longer than the file
        lying.extend(0u64.to_le_bytes());
        lying.extend(MARK);
        assert!(split(&lying).is_none());
        lying[48..56].copy_from_slice(&4u64.to_le_bytes());
        assert_eq!(split(&lying).map(|(own, small, size, _)| (own.len(), small.len(), size)), Some((36, 4, 10)));
    }
}
