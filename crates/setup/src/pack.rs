//! The installer is one file: this program, and behind it Dust itself, made small by Windows' own compression.
//! Without what is behind it, the same program is the uninstaller.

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

fn split(file: &[u8]) -> Option<(&[u8], &[u8], usize, u64)> {
    let (body, tail) = file.split_at_checked(file.len().checked_sub(TAIL)?)?;
    let number = |at: usize| u64::from_le_bytes(tail[at..at + 8].try_into().unwrap_or_default());
    if &tail[24..] != MARK || number(0) > LARGEST {
        return None;
    }
    let (own, small) = body.split_at_checked(body.len().checked_sub(usize::try_from(number(8)).ok()?)?)?;
    Some((own, small, number(0) as usize, number(16)))
}

/// This program alone, and Dust.
pub fn open() -> io::Result<(Vec<u8>, Vec<u8>)> {
    let file = fs::read(std::env::current_exe()?)?;
    let (own, small, size, expected) = split(&file).ok_or_else(damaged)?;
    let mut program = vec![0; size];
    let mut handle = DECOMPRESSOR_HANDLE::default();
    unsafe {
        CreateDecompressor(COMPRESS_ALGORITHM_LZMS, None, &mut handle).map_err(io::Error::other)?;
        let done = Decompress(handle, Some(small.as_ptr().cast()), small.len(), Some(program.as_mut_ptr().cast()), size, None);
        let _ = CloseDecompressor(handle);
        done.map_err(|_| damaged())?;
    }
    if sum(&program) != expected { Err(damaged()) } else { Ok((own.to_vec(), program)) }
}

/// Whether there is a Dust in this file at all.
pub fn is_full() -> bool {
    let whole = || -> io::Result<bool> {
        use std::io::{Read, Seek, SeekFrom};
        let mut file = fs::File::open(std::env::current_exe()?)?;
        file.seek(SeekFrom::End(-(MARK.len() as i64)))?;
        let mut end = [0; 8];
        file.read_exact(&mut end)?;
        Ok(&end == MARK)
    };
    whole().unwrap_or(false)
}

/// Makes the installer.
pub fn make(program: &Path, to: &Path) -> io::Result<()> {
    let own = fs::read(std::env::current_exe()?)?;
    let own = split(&own).map_or(&own[..], |(own, ..)| own);
    let program = fs::read(program)?;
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
