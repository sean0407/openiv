//! What `OPENWHY_API` may be. `build.rs` has this file as well, so it needs
//! nothing but the standard library.
//!
//! - `https://host` or `https://host:port`, and nothing else: no path but a slash
//!   at the end, no name or password, no query.
//! - With `here` also `http://127.0.0.1:<port>`, a stand-in on this Mac. `build.rs`
//!   only lets a debug build have one.

/// Without the slash at the end; or why it can't be.
pub fn checked(url: &str, here: bool) -> Result<&str, &'static str> {
    let url = url.strip_suffix('/').unwrap_or(url);
    let port = |p: &str| p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|p| p > 0);
    if let Some(p) = url.strip_prefix("http://127.0.0.1:") {
        return if here && port(p) { Ok(url) } else { Err("http://127.0.0.1:<port> is only for a debug build") };
    }
    let host = url.strip_prefix("https://").ok_or("it must begin with https://")?;
    let host = match host.split_once(':') {
        Some((h, p)) if port(p) => h,
        Some(_) => return Err("there is something other than a port behind the host"),
        None => host,
    };
    let good = host.split('.').all(|part| !part.is_empty() && !part.starts_with('-') && !part.ends_with('-') && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
    if good { Ok(url) } else { Err("there may be nothing but https:// and the host: no path, no name, no query") }
}

#[cfg(test)]
mod tests {
    use super::checked;

    #[test]
    fn it_is_https_and_a_host_or_the_build_stops() {
        for good in ["https://api.example.com", "https://api.example.com/", "https://api.example.com:8443", "https://a-b.example.com"] {
            assert_eq!(checked(good, false), Ok(good.trim_end_matches('/')));
        }
        for bad in [
            "", " ", "https://", "https:///", "https://api.example.com/v1", "https://api.example.com//", "https://api.example.com?a=b", "https://api.example.com/?a", "https://api.example.com#a", "https://me@example.com",
            "https://me:word@example.com", "https://example.com:80@other.example", "https://api.example.com:", "https://api.example.com:0", "https://api.example.com:+80", "https://api.example.com:70000", "https://a b.example.com",
            " https://api.example.com", "https://api.example.com ", "https://api.example.com\n", "https://.example.com", "https://api..example.com", "https://-a.example.com", "HTTP://api.example.com", "http://api.example.com",
            "http://localhost:8787", "http://127.0.0.1", "http://127.0.0.1:", "http://127.0.0.1:0", "http://127.0.0.1:80/v1", "http://127.0.0.1:80@example.com", "http://127.0.0.1.example.com:80", "ftp://example.com",
        ] {
            assert!(checked(bad, true).is_err() && checked(bad, false).is_err(), "{bad:?}");
        }
        assert_eq!(checked("http://127.0.0.1:8787", true), Ok("http://127.0.0.1:8787"));
        assert!(checked("http://127.0.0.1:8787", false).is_err(), "not in what others get");
    }

    /// The same rule, before anything is built.
    #[test]
    fn the_build_goes_by_it() {
        let build = include_str!("../../build.rs");
        assert!(build.contains("src/interview/address.rs") && build.contains("cargo:rerun-if-env-changed=OPENWHY_API") && build.contains("address::checked(&url, debug)"));
    }
}
