use std::{
    io::Read,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use reqwest::{
    blocking::Client,
    header::{ACCEPT, CONTENT_TYPE, LOCATION},
    redirect::Policy,
};
use url::{Host, Url};

use crate::{IngestError, error::invalid};

fn public_v4(addr: Ipv4Addr) -> bool {
    let [a, b, c, _] = addr.octets();
    !(matches!(a, 0 | 10 | 127 | 224..=255)
        || a == 100 && (64..=127).contains(&b)
        || a == 169 && b == 254
        || a == 172 && (16..=31).contains(&b)
        || a == 192 && (b == 168 || b == 0 && matches!(c, 0 | 2) || b == 88 && c == 99)
        || a == 198 && (matches!(b, 18 | 19) || b == 51 && c == 100)
        || a == 203 && b == 0 && c == 113)
}

fn public_v6(addr: Ipv6Addr) -> bool {
    if let Some(mapped) = addr.to_ipv4_mapped() {
        return public_v4(mapped);
    }
    let [a, b, ..] = addr.segments();
    (0x2000..=0x3fff).contains(&a)
        && a != 0x2002
        && a != 0x3fff
        && !(a == 0x2001 && (b <= 0x1ff || b == 0x0db8))
}

pub(super) fn public(addr: IpAddr) -> bool {
    match addr {
        IpAddr::V4(v) => public_v4(v),
        IpAddr::V6(v) => public_v6(v),
    }
}

fn validate_url(url: &Url) -> Result<(), IngestError> {
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(IngestError::UnsafeUrl(
            "expected credential-free HTTP or HTTPS",
        ));
    }
    if url.port().is_some() {
        return Err(IngestError::UnsafeUrl("use the scheme's standard port"));
    }
    let valid = match url.host() {
        Some(Host::Ipv4(ip)) => public_v4(ip),
        Some(Host::Ipv6(ip)) => public_v6(ip),
        Some(Host::Domain(d)) => {
            let d = d.trim_end_matches('.');
            d.contains('.')
                && !["localhost", "local", "internal", "home.arpa"]
                    .iter()
                    .any(|suffix| {
                        d == *suffix
                            || d.strip_suffix(suffix)
                                .is_some_and(|prefix| prefix.ends_with('.'))
                    })
        }
        None => false,
    };
    if !valid {
        return Err(IngestError::UnsafeUrl("destination is not public"));
    }
    Ok(())
}

pub(super) fn validate_destination(
    url: &Url,
    chapter: &Url,
    image_hosts: &[String],
) -> Result<(), IngestError> {
    validate_url(url)?;
    if chapter.scheme() == "https" && url.scheme() != "https" {
        return Err(IngestError::UnsafeUrl("HTTPS source downgrades transport"));
    }
    let host = url.host_str().unwrap_or_default().trim_end_matches('.');
    let chapter_host = chapter.host_str().unwrap_or_default().trim_end_matches('.');
    if host != chapter_host && !image_hosts.iter().any(|allowed| allowed == host) {
        return Err(IngestError::UnsafeUrl(
            "destination host is outside the declared source policy",
        ));
    }
    Ok(())
}

pub(super) fn parse_url(raw: &str) -> Result<Url, IngestError> {
    if raw.trim() != raw || raw.chars().any(char::is_control) || raw.contains('\\') {
        return Err(IngestError::UnsafeUrl("invalid characters"));
    }
    let mut url = Url::parse(raw).map_err(|_| IngestError::UnsafeUrl("invalid URL"))?;
    validate_url(&url)?;
    url.set_fragment(None);
    Ok(url)
}

pub(super) fn remaining(deadline: Instant) -> Result<Duration, IngestError> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
        .ok_or(IngestError::Timeout("source retrieval"))
}

pub(super) fn dns_addresses(
    domain: &str,
    port: u16,
    deadline: Instant,
) -> Result<Vec<SocketAddr>, IngestError> {
    static WORKERS: AtomicUsize = AtomicUsize::new(0);
    let timeout = remaining(deadline)?;
    WORKERS
        .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
            (n < 8).then_some(n + 1)
        })
        .map_err(|_| IngestError::Limit("concurrent DNS lookups"))?;
    struct Active;
    impl Drop for Active {
        fn drop(&mut self) {
            WORKERS.fetch_sub(1, Ordering::AcqRel);
        }
    }
    let active = Active;
    let (tx, rx) = mpsc::sync_channel(1);
    // An absolute DNS name avoids resolver search suffixes for public input.
    let name = format!("{}.", domain.trim_end_matches('.'));
    thread::Builder::new()
        .name("ingest-dns".into())
        .spawn(move || {
            let _active = active;
            let addrs = (name.as_str(), port)
                .to_socket_addrs()
                .map(|r| r.collect::<Vec<_>>());
            let _ = tx.send(addrs);
        })
        .map_err(IngestError::Response)?;
    let addresses = rx
        .recv_timeout(timeout)
        .map_err(|e| match e {
            mpsc::RecvTimeoutError::Timeout => IngestError::Timeout("DNS lookup"),
            mpsc::RecvTimeoutError::Disconnected => invalid("DNS", "resolver stopped"),
        })?
        .map_err(IngestError::Response)?;
    if addresses.is_empty() || addresses.iter().any(|addr| !public(addr.ip())) {
        return Err(IngestError::UnsafeUrl(
            "DNS did not resolve only to public addresses",
        ));
    }
    Ok(addresses)
}

pub(super) fn http_error(error: reqwest::Error) -> IngestError {
    if error.is_timeout() {
        IngestError::Timeout("source retrieval")
    } else {
        IngestError::Http(error.without_url())
    }
}

pub(super) fn fetch(
    mut url: Url,
    chapter: &Url,
    image_hosts: &[String],
    deadline: Instant,
    limit: u64,
    image: bool,
) -> Result<(Url, Option<String>, Vec<u8>), IngestError> {
    let mut visited = Vec::new();
    for _ in 0..=5 {
        validate_destination(&url, chapter, if image { image_hosts } else { &[] })?;
        if visited.contains(&url) {
            return Err(invalid("HTTP redirect", "redirect loop"));
        }
        visited.push(url.clone());
        let mut builder = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .retry(reqwest::retry::never());
        if let Some(Host::Domain(domain)) = url.host() {
            let addresses = dns_addresses(
                domain,
                url.port_or_known_default()
                    .ok_or(IngestError::UnsafeUrl("no standard port"))?,
                deadline,
            )?;
            builder = builder.resolve_to_addrs(domain, &addresses);
        }
        let timeout = remaining(deadline)?;
        let client = builder
            .timeout(timeout)
            .connect_timeout(timeout)
            .build()
            .map_err(http_error)?;
        let response = client
            .get(url.clone())
            .timeout(remaining(deadline)?)
            .header(
                ACCEPT,
                if image {
                    "image/*"
                } else {
                    "text/html, application/xhtml+xml"
                },
            )
            .send()
            .map_err(http_error)?;
        match interpret_response(&url, response, deadline, limit, image)? {
            HttpResponse::Redirect(next) => url = next,
            HttpResponse::Body(media, bytes) => return Ok((url, media, bytes)),
        }
    }
    Err(IngestError::Limit("HTTP redirects"))
}

pub(super) enum HttpResponse {
    Redirect(Url),
    Body(Option<String>, Vec<u8>),
}

pub(super) fn interpret_response(
    url: &Url,
    mut response: reqwest::blocking::Response,
    deadline: Instant,
    limit: u64,
    image: bool,
) -> Result<HttpResponse, IngestError> {
    let status = response.status();
    if matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308) {
        let location = response
            .headers()
            .get(LOCATION)
            .and_then(|h| h.to_str().ok())
            .ok_or_else(|| invalid("HTTP redirect", "missing or invalid Location header"))?;
        if location.contains('\\') || location.chars().any(char::is_control) {
            return Err(IngestError::UnsafeUrl("invalid redirect location"));
        }
        let mut next = url
            .join(location)
            .map_err(|_| IngestError::UnsafeUrl("invalid redirect location"))?;
        if url.scheme() == "https" && next.scheme() != "https" {
            return Err(IngestError::UnsafeUrl(
                "HTTPS redirect downgrades transport",
            ));
        }
        next.set_fragment(None);
        return Ok(HttpResponse::Redirect(next));
    }
    if status != reqwest::StatusCode::OK {
        return Err(IngestError::HttpStatus(status));
    }
    if response
        .headers()
        .contains_key(reqwest::header::CONTENT_RANGE)
    {
        return Err(invalid(
            "HTTP response",
            "unexpected Content-Range for full request",
        ));
    }
    let media = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .map(str::to_owned);
    if let Some(kind) = media
        .as_deref()
        .and_then(|v| v.split(';').next())
        .map(|v| v.trim().to_ascii_lowercase())
        && if image {
            !kind.starts_with("image/")
        } else {
            !matches!(kind.as_str(), "text/html" | "application/xhtml+xml")
        }
    {
        return Err(invalid("HTTP response", "unexpected content type"));
    }
    if response.content_length().is_some_and(|n| n > limit) {
        return Err(IngestError::Limit("HTTP response size"));
    }
    let mut bytes = Vec::new();
    let mut buf = [0; 16 * 1024];
    loop {
        remaining(deadline)?;
        let n = response.read(&mut buf).map_err(|error| {
            if error.kind() == std::io::ErrorKind::TimedOut
                || error
                    .get_ref()
                    .and_then(|e| e.downcast_ref::<reqwest::Error>())
                    .is_some_and(reqwest::Error::is_timeout)
            {
                IngestError::Timeout("source retrieval")
            } else {
                IngestError::Response(error)
            }
        })?;
        remaining(deadline)?;
        if n == 0 {
            break;
        }
        if bytes.len() as u64 + n as u64 > limit {
            return Err(IngestError::Limit("HTTP response size"));
        }
        bytes.extend_from_slice(&buf[..n]);
    }
    Ok(HttpResponse::Body(media, bytes))
}
