use super::*;
use std::{
    fs,
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpListener},
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn local_response(
    wire: &[u8],
    stall: Duration,
    check: impl FnOnce(reqwest::blocking::Response) -> TestResult,
) -> TestResult {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    listener.set_nonblocking(true)?;
    let target = format!("http://{}/fixture", listener.local_addr()?);
    let client = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(Duration::from_millis(450))
        .build()?;
    thread::scope(|scope| {
        let peer = scope.spawn(move || -> io::Result<()> {
            let deadline = Instant::now() + Duration::from_secs(2);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error)
                        if error.kind() == io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        thread::sleep(Duration::from_millis(2))
                    }
                    Err(error) => return Err(error),
                }
            };
            // Windows can inherit the listener's nonblocking mode before request bytes arrive.
            stream.set_nonblocking(false)?;
            stream.set_read_timeout(Some(Duration::from_secs(1)))?;
            stream.set_write_timeout(Some(Duration::from_secs(1)))?;
            let mut request = [0; 1024];
            if stream.read(&mut request)? == 0 {
                return Err(io::Error::other(
                    "fixture client closed before sending a request",
                ));
            }
            stream.write_all(wire)?;
            if !stall.is_zero() {
                thread::sleep(stall);
            }
            Ok(())
        });
        let checked = client
            .get(target)
            .send()
            .map_err(Box::<dyn std::error::Error>::from)
            .and_then(check);
        peer.join()
            .map_err(|_| "loopback response fixture panicked")??;
        checked
    })
}

#[test]
fn response_contract_reads_typesized_html_and_image_payloads() -> TestResult {
    let origin = Url::parse("https://example.org/fiction/start")?;
    for (wire, use_image, expected_header, body) in [
        (b"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=windows-1252\r\nContent-Length: 4\r\nConnection: close\r\n\r\ncaf\xe9".as_slice(), false, "text/html; charset=windows-1252", b"caf\xe9".as_slice()),
        (b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n4\r\n\x89PNG\r\n0\r\n\r\n", true, "image/png", b"\x89PNG".as_slice()),
    ] {
        local_response(wire, Duration::ZERO, |response| {
            let result = interpret_response(&origin, response, Instant::now() + Duration::from_secs(2), 4, use_image)?;
            let HttpResponse::Body(media, bytes) = result else { return Err("body was classified as redirect".into()) };
            assert_eq!(media.as_deref(), Some(expected_header));
            assert_eq!(bytes, body);
            if !use_image {
                assert_eq!(decode(&bytes, media.as_deref())?, "café");
            }
            Ok(())
        })?;
    }
    Ok(())
}

fn snapshot_fixture(work: &Path, body: &[u8]) -> Result<BookDocument, Box<dyn std::error::Error>> {
    let origin = Url::parse("https://example.org/start")?;
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut destination = None;
    local_response(b"HTTP/1.1 302 Found\r\nLocation: /chapter\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", Duration::ZERO, |response| {
        if let HttpResponse::Redirect(url) = interpret_response(&origin, response, deadline, 0, false)? {
            destination = Some(url);
        }
        Ok(())
    })?;
    let destination = destination.ok_or("missing redirect destination")?;
    let mut wire = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=windows-1252\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).into_bytes();
    wire.extend_from_slice(body);
    let mut chapter = None;
    local_response(&wire, Duration::ZERO, |response| {
        let HttpResponse::Body(media, raw) =
            interpret_response(&destination, response, deadline, MAX_TEXT_BYTES, false)?
        else {
            return Err("unexpected redirect".into());
        };
        chapter = Some(import_fetched_chapter(
            (destination, media, raw),
            &work.join("assets"),
            &[],
            deadline,
            Some(work),
        ));
        Ok(())
    })?;
    Ok(chapter.ok_or("missing imported chapter")??)
}

#[test]
fn web_snapshot_case() -> TestResult {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = tmp.path();
    let bytes = b"<article><h1>Caf\xe9</h1><p>First.</p></article>";
    let book = snapshot_fixture(work, bytes)?;
    assert_eq!(book.chapters[0].title, "Café");
    let binding = book.chapters[0]
        .provenance
        .as_ref()
        .ok_or("missing provenance")?;
    assert_eq!(binding.source_locator.as_deref(), Some("source.html"));
    assert_eq!(fs::read(work.join("source.html"))?, bytes);
    assert_eq!(binding.source_sha256, sha256_bytes(bytes));
    assert_eq!(book.source_sha256, binding.source_sha256);
    let metadata: serde_json::Value =
        serde_json::from_slice(&fs::read(work.join("source.html.json"))?)?;
    assert_eq!(metadata["sha256"], book.source_sha256);
    assert_eq!(metadata["content_type"], "text/html; charset=windows-1252");
    Ok(())
}

#[test]
fn web_snapshot_control() -> TestResult {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = tmp.path();
    let original = b"<article><h1>Chapter</h1><p>First.</p></article>";
    let first = snapshot_fixture(work, original)?;
    assert_eq!(
        snapshot_fixture(work, original)?.source_sha256,
        first.source_sha256
    );
    assert!(snapshot_fixture(work, b"<p>Different chapter.</p>").is_err());
    assert_eq!(fs::read(work.join("source.html"))?, original);
    Ok(())
}

#[test]
fn response_redirect_contract_resolves_locations_without_following_them() -> TestResult {
    let origin = Url::parse("https://example.org/fiction/start")?;
    local_response(b"HTTP/1.1 307 Redirect\r\nLocation: ../next#anchor\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", Duration::ZERO, |response| {
        let result = interpret_response(&origin, response, Instant::now() + Duration::from_secs(2), 0, false)?;
        let HttpResponse::Redirect(next) = result else { return Err("redirect was classified as body".into()) };
        assert_eq!(next.as_str(), "https://example.org/next");
        Ok(())
    })?;
    for (wire, expected) in [
        (b"HTTP/1.1 302 Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".as_slice(), "missing or invalid Location header"),
        (b"HTTP/1.1 302 Found\r\nLocation: http://example.org/no\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", "HTTPS redirect downgrades transport"),
        (b"HTTP/1.1 302 Found\r\nLocation: https://[invalid\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", "invalid redirect location"),
        (b"HTTP/1.1 302 Found\r\nLocation: local\\invalid\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", "invalid redirect location"),
    ] {
        local_response(wire, Duration::ZERO, |response| {
            let Err(error) = interpret_response(&origin, response, Instant::now() + Duration::from_secs(2), 0, false) else { return Err("malformed redirect accepted".into()) };
            assert!(error.to_string().contains(expected), "{error}");
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn web_origin_case() -> TestResult {
    let chapter = Url::parse("https://reader.example/chapter")?;
    let images = ["pictures.example".to_owned()];
    let mut accepted = Vec::new();
    for (destination, allowed) in [
        ("https://pictures.example/elsewhere", &[][..]),
        ("https://unlisted.example/image.png", images.as_slice()),
        ("http://reader.example/chapter", &[][..]),
        ("http://pictures.example/image.png", images.as_slice()),
    ] {
        if validate_destination(&Url::parse(destination)?, &chapter, allowed).is_ok() {
            accepted.push(destination);
        }
    }
    assert!(
        accepted.is_empty(),
        "accepted destinations outside the policy: {accepted:?}"
    );
    Ok(())
}

#[test]
fn web_origin_control() -> TestResult {
    let chapter = Url::parse("https://reader.example/chapter")?;
    let images = ["pictures.example".to_owned()];
    for (destination, allowed) in [
        ("https://READER.example./next", &[][..]),
        ("https://reader.example/image.png", images.as_slice()),
        ("https://pictures.example/image.png", images.as_slice()),
    ] {
        validate_destination(&Url::parse(destination)?, &chapter, allowed)?;
    }
    Ok(())
}

#[test]
fn response_contract_refuses_bad_status_types_sizes_and_incomplete_bodies() -> TestResult {
    let origin = Url::parse("https://example.org/fiction/start")?;
    for (wire, expected) in [
        (b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".as_slice(), "404"),
        (b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}", "unexpected content type"),
        (b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\nConnection: close\r\n\r\n", "HTTP response size"),
        (b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n8\r\nToo long\r\n0\r\n\r\n", "HTTP response size"),
        (b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\ncut", "could not read source response"),
    ] {
        local_response(wire, Duration::ZERO, |response| {
            let Err(error) = interpret_response(&origin, response, Instant::now() + Duration::from_secs(2), 5, false) else { return Err("invalid response accepted".into()) };
            assert!(error.to_string().contains(expected), "{error}");
            Ok(())
        })?;
    }
    local_response(
        b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\ncut",
        Duration::from_millis(600),
        |response| {
            assert!(matches!(
                interpret_response(
                    &origin,
                    response,
                    Instant::now() + Duration::from_secs(2),
                    5,
                    false
                ),
                Err(IngestError::Timeout("source retrieval"))
            ));
            Ok(())
        },
    )?;
    Ok(())
}

#[test]
fn web_partial_case() -> TestResult {
    let origin = Url::parse("https://example.org/chapter")?;
    for (wire, image) in [
        (b"HTTP/1.1 206 Partial Content\r\nContent-Type: text/html\r\nContent-Length: 8\r\nConnection: close\r\n\r\n<p>A</p>".as_slice(), false),
        (b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Range: bytes 0-3/10\r\nContent-Length: 4\r\nConnection: close\r\n\r\n\x89PNG".as_slice(), true),
    ] {
        local_response(wire, Duration::ZERO, |response| {
            assert!(interpret_response(&origin, response, Instant::now() + Duration::from_secs(2), 32, image).is_err(), "accepted a partial document");
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn web_partial_control() -> TestResult {
    let origin = Url::parse("https://example.org/chapter")?;
    for (wire, image, expected) in [
        (b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 8\r\nConnection: close\r\n\r\n<p>A</p>".as_slice(), false, b"<p>A</p>".as_slice()),
        (b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: 4\r\nConnection: close\r\n\r\n\x89PNG".as_slice(), true, b"\x89PNG".as_slice()),
    ] {
        local_response(wire, Duration::ZERO, |response| {
            let result = interpret_response(&origin, response, Instant::now() + Duration::from_secs(2), 32, image)?;
            assert!(matches!(result, HttpResponse::Body(_, body) if body == expected));
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn browser_encoding_precedence_preserves_declared_text() -> TestResult {
    let bom = [0xef, 0xbb, 0xbf, 0xd8, 0xa7];
    assert_eq!(decode(&bom, Some("text/html; charset=windows-1252"))?, "ا");
    assert_eq!(
        decode(b"caf\xe9", Some("text/html; CHARSET='windows-1252'"))?,
        "café"
    );
    assert_eq!(
        decode(b"<META charset=windows-1252>caf\xe9", None)?,
        "<META charset=windows-1252>café"
    );
    assert_eq!(decode(b"caf\xe9", None)?, "café");
    assert!(matches!(
        decode(b"\xff", Some("text/html; charset=utf-8")),
        Err(IngestError::Invalid {
            format: "HTML encoding",
            ..
        })
    ));
    Ok(())
}

#[test]
fn local_destinations_and_expired_requests_refuse_before_fetch() -> TestResult {
    for input in [
        "http://localhost/",
        "http://127.0.0.1/",
        "http://service.local/",
        "http://[::1]/",
    ] {
        assert!(matches!(
            fetch_url(input, 1),
            Err(IngestError::UnsafeUrl("destination is not public"))
        ));
    }
    for input in [
        " https://example.org",
        "https://example.org/\n",
        "https://example.org/\\a",
    ] {
        assert!(matches!(
            parse_url(input),
            Err(IngestError::UnsafeUrl("invalid characters"))
        ));
    }
    assert!(matches!(
        parse_url("https://example.org:8443/"),
        Err(IngestError::UnsafeUrl("use the scheme's standard port"))
    ));
    assert!(matches!(
        parse_url("https://user@example.org/"),
        Err(IngestError::UnsafeUrl(
            "expected credential-free HTTP or HTTPS"
        ))
    ));
    assert!(matches!(
        fetch_url("https://example.org/", 0),
        Err(IngestError::Timeout("source retrieval"))
    ));
    assert!(matches!(
        import_url("https://example.org/", Path::new("unused"), 0),
        Err(IngestError::Timeout("source retrieval"))
    ));
    assert!(matches!(
        remaining(Instant::now()),
        Err(IngestError::Timeout("source retrieval"))
    ));
    assert!(remaining(Instant::now() + Duration::from_secs(1))? > Duration::ZERO);
    let local = Url::parse("http://[::1]/")?;
    assert!(matches!(
        fetch(
            local.clone(),
            &local,
            &[],
            Instant::now() + Duration::from_secs(1),
            512,
            false
        ),
        Err(IngestError::UnsafeUrl(_))
    ));
    Ok(())
}

#[test]
fn resolver_refuses_loopback_and_http_errors_omit_urls() -> TestResult {
    let result = dns_addresses("localhost", 80, Instant::now() + Duration::from_secs(2));
    assert!(matches!(
        result,
        Err(IngestError::UnsafeUrl(_) | IngestError::Response(_) | IngestError::Timeout(_))
    ));
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let url = format!("http://{}/private", listener.local_addr()?);
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_millis(200))
        .build()?;
    let Err(error) = client.get(&url).send() else {
        return Err("idle local HTTP peer unexpectedly returned headers".into());
    };
    assert!(matches!(
        http_error(error),
        IngestError::Timeout("source retrieval")
    ));
    let Err(error) = client.get(&url).header("invalid header", "value").send() else {
        return Err("invalid header unexpectedly sent".into());
    };
    let IngestError::Http(redacted) = http_error(error) else {
        return Err("wrong classification for invalid header".into());
    };
    assert!(redacted.url().is_none());
    Ok(())
}

#[test]
fn local_link_classifier_retains_supported_destinations() -> TestResult {
    let loc = Url::parse("https://example.org/story?edition=2")?;
    // Ensure the selected chapter, not the backing URL, owns an intra-page fragment.
    let chapter = parse_html_chapter(
        "<article><p><a href='story?edition=2#finish'>End</a> <a href='/terms'>Terms</a> <a href='javascript:void(0)'>Inactive</a></p><p id='finish'>Finish</p></article>",
        Some(loc.as_str()),
        None,
    )?;
    let target = format!("#{}", chapter.blocks[1].id());
    let links: Vec<_> = chapter.blocks[0]
        .runs()
        .iter()
        .filter_map(|run| run.hyperlink.as_deref())
        .collect();
    assert_eq!(links, [target.as_str(), "https://example.org/terms"]);
    assert_eq!(
        web_link("file:///tmp/a", None, &dom::Anchors::default(), None)?,
        None
    );
    Ok(())
}
