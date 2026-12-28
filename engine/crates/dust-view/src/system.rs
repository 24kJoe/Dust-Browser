//! What only Windows knows: the time zone, and numbers nobody can guess.

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Globalization::ucal_getDefaultTimeZone;
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime};

pub fn random(bytes: &mut [u8]) {
    let result = unsafe { BCryptGenRandom(None, bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    assert!(result.is_ok(), "Windows has no random numbers");
}

/// How many minutes the clock on the wall is ahead at a time, given in milliseconds since 1970.
pub fn offset(time: f64) -> f64 {
    /// From 1601 to 1970, in the unit of `FILETIME`.
    const START: f64 = 116_444_736_000_000_000.0;
    let ticks = time * 10_000.0 + START;
    if !(0.0..2.6e18).contains(&ticks) {
        return 0.0;
    }
    let split = |t: u64| FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
    let join = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    // Whole seconds are enough, and come through without loss.
    let ticks = ticks as u64 / 10_000_000 * 10_000_000;
    let (mut utc, mut local, mut back) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    let done = unsafe {
        FileTimeToSystemTime(&split(ticks), &mut utc).and_then(|_| SystemTimeToTzSpecificLocalTime(None, &utc, &mut local)).and_then(|_| SystemTimeToFileTime(&local, &mut back))
    };
    if done.is_err() { 0.0 } else { (join(back) as i64 - ticks as i64) as f64 / 600_000_000.0 }
}

/// Its name, such as `Europe/Berlin`.
pub fn time_zone() -> String {
    let mut name = [0u16; 64];
    let mut error = Default::default();
    let length = unsafe { ucal_getDefaultTimeZone(name.as_mut_ptr(), name.len() as i32, &mut error) };
    let name = String::from_utf16_lossy(&name[..(length.max(0) as usize).min(name.len())]);
    if error.0 > 0 || name.is_empty() { "UTC".into() } else { name }
}

#[cfg(test)]
mod tests {
    #[test]
    fn asks_windows() {
        let zone = super::time_zone();
        assert!(!zone.is_empty());
        for time in [0.0, 1.7e12, 1.72e12] {
            let offset = super::offset(time);
            assert!((-720.0..=840.0).contains(&offset) && offset % 15.0 == 0.0, "{offset} in {zone}");
        }
        let (mut a, mut b) = ([0; 16], [0; 16]);
        super::random(&mut a);
        super::random(&mut b);
        assert_ne!(a, b);
    }
}
