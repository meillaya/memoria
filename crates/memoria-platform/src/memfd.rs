//! Anonymous in-memory file descriptors for Wayland keymaps.

#[cfg(target_os = "linux")]
pub fn bytes(name: &str, data: &[u8]) -> std::io::Result<std::os::fd::OwnedFd> {
    use std::io::{Seek, Write};
    use std::os::fd::FromRawFd;

    let cname = std::ffi::CString::new(name)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "nul in memfd name"))?;
    // SAFETY: `cname` is a valid NUL-terminated string; memfd_create has no
    // other preconditions and returns a new owned file descriptor on success.
    let fd = unsafe { libc::memfd_create(cname.as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the descriptor was just created by memfd_create and is not owned
    // by anything else, so File takes ownership without double-closing.
    let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
    file.write_all(data)?;
    file.flush()?;
    // Rewind so callers that read the fd directly start at the beginning
    // (mmap'ers ignore the file offset, but tests/readers do not).
    file.rewind()?;
    Ok(file.into())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::io::Read;

    #[test]
    fn memfd_roundtrips_bytes() {
        let fd = super::bytes("memoria-test", b"hello").unwrap();
        let mut f = std::fs::File::from(fd);
        let mut s = String::new();
        f.read_to_string(&mut s).unwrap();
        assert_eq!(s, "hello");
    }
}
