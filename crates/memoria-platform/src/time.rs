//! Local time formatting for history and diagnostics. Uses libc `localtime_r`
//! (thread-safe) with audited unsafe, since formatting timestamps is an OS
//! concern.

/// Format Unix milliseconds as `YYYY-MM-DD HH:MM` in the local timezone.
pub fn format_local(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    #[cfg(unix)]
    {
        // SAFETY: `localtime_r` writes into the provided `tm` and reads a valid
        // `time_t` pointer; both live for the duration of the call. The buffer
        // is zero-initialized and large enough for the formatted string.
        unsafe {
            let t = secs as libc::time_t;
            let mut tm: libc::tm = std::mem::zeroed();
            if libc::localtime_r(&t, &mut tm).is_null() {
                return fallback(secs);
            }
            let mut buf = [0i8; 32];
            let fmt = b"%Y-%m-%d %H:%M\0";
            let n = libc::strftime(
                buf.as_mut_ptr(),
                buf.len(),
                fmt.as_ptr() as *const libc::c_char,
                &tm,
            );
            if n == 0 {
                return fallback(secs);
            }
            let bytes: Vec<u8> = buf[..n].iter().map(|&c| c as u8).collect();
            String::from_utf8(bytes).unwrap_or_else(|_| fallback(secs))
        }
    }
    #[cfg(not(unix))]
    {
        fallback(secs)
    }
}

fn fallback(secs: i64) -> String {
    format!("{secs}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_a_timestamp() {
        let s = format_local(1_700_000_000_000);
        assert_eq!(s.len(), 16, "{s}");
        assert!(s.contains('-') && s.contains(':'));
    }
}
