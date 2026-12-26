//! Fetching a file over HTTPS with what Windows brings along (WinHTTP): the system's proxy, certificates and TLS.
//!
//! Loading it takes a few megabytes that the process keeps, so call it from a process that ends soon.

use std::time::Duration;

use crate::Error;

/// Fetches `url`, following redirects to other HTTPS addresses, and returns the status and the body. `accept` is the
/// media type asked for. Fails when it takes longer than `timeout` or the body is longer than `limit` bytes.
pub fn get(url: &str, accept: &str, timeout: Duration, limit: usize) -> Result<(u32, Vec<u8>), Error> {
    if !url.starts_with("https://") {
        return Err(Error::Invalid(format!("not an HTTPS address: {url}")));
    }
    #[cfg(windows)]
    {
        crate::sys::http::get(url, accept, timeout, limit)
    }
    #[cfg(not(windows))]
    {
        let _ = (accept, timeout, limit);
        Err(Error::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_is_fetched() {
        for url in ["http://example.com/x", "file:///c:/x", "ftp://example.com", ""] {
            let err = get(url, "*/*", Duration::from_secs(1), 10).expect_err("refused");
            assert!(matches!(err, Error::Invalid(_)), "{url}: {err}");
        }
    }
}
