//! Deterministic transport-mock tests for the single remote-image
//! downloader: redirects, private destinations, size caps,
//! content-type, failures, and credential-free requests.

use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

const START: &str = "https://cdn.akamai.steamstatic.com/steam/apps/1/library_600x900.jpg";

fn jpeg_body(seed: u8) -> Vec<u8> {
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xe0];
    bytes.resize(700, seed);
    bytes
}

fn response(
    status: u16,
    location: Option<&str>,
    content_type: Option<&str>,
    body: Vec<u8>,
) -> RemoteResponse {
    RemoteResponse {
        status,
        location: location.map(str::to_owned),
        content_type: content_type.map(str::to_owned),
        body,
    }
}

fn mock(
    expect: Vec<(&'static str, RemoteResponse)>,
) -> impl Fn(&str, u64) -> Option<RemoteResponse> {
    move |url, _max| {
        expect
            .iter()
            .find(|(expected, _)| *expected == url)
            .map(|(_, response)| RemoteResponse {
                status: response.status,
                location: response.location.clone(),
                content_type: response.content_type.clone(),
                body: response.body.clone(),
            })
    }
}

#[test]
fn redirects_are_followed_only_to_revalidated_allowlisted_https_urls() {
    const NEXT: &str = "https://cdn.steamgriddb.com/grid/1.png";
    let fetch = mock(vec![
        (START, response(302, Some(NEXT), None, vec![])),
        (NEXT, response(200, None, Some("image/jpeg"), jpeg_body(1))),
    ]);
    let bytes = download_validated_image(START, None, 4096, &fetch).expect("valid redirect chain");
    assert_eq!(bytes, jpeg_body(1));

    let calls = AtomicUsize::new(0);
    let evil = mock(vec![
        (
            START,
            response(302, Some("https://evilsteamstatic.com/x.jpg"), None, vec![]),
        ),
        (
            "https://evilsteamstatic.com/x.jpg",
            response(200, None, Some("image/jpeg"), jpeg_body(2)),
        ),
    ]);
    let result = download_validated_image(START, None, 4096, &|url, max| {
        calls.fetch_add(1, Ordering::SeqCst);
        evil(url, max)
    });
    assert!(result.is_none(), "lookalike host redirect must be refused");
    assert_eq!(calls.load(Ordering::SeqCst), 1, "never fetched the bad hop");

    let private = mock(vec![
        (
            START,
            response(302, Some("https://192.168.1.20/x.jpg"), None, vec![]),
        ),
        (
            "https://192.168.1.20/x.jpg",
            response(200, None, Some("image/jpeg"), jpeg_body(3)),
        ),
    ]);
    assert!(
        download_validated_image(START, None, 4096, &private).is_none(),
        "literal private redirect destination refused"
    );

    let http = mock(vec![(
        START,
        response(
            307,
            Some("http://cdn.akamai.steamstatic.com/x.jpg"),
            None,
            vec![],
        ),
    )]);
    assert!(download_validated_image(START, None, 4096, &http).is_none());
}

#[test]
fn redirect_loops_and_excess_hops_terminate() {
    let urls = [
        "https://cdn.akamai.steamstatic.com/a.jpg",
        "https://cdn.akamai.steamstatic.com/b.jpg",
        "https://cdn.akamai.steamstatic.com/c.jpg",
        "https://cdn.akamai.steamstatic.com/d.jpg",
        "https://cdn.akamai.steamstatic.com/e.jpg",
    ];
    let calls = AtomicUsize::new(0);
    let fetch = |url: &str, _: u64| {
        calls.fetch_add(1, Ordering::SeqCst);
        let index = urls.iter().position(|candidate| *candidate == url)?;
        let next = urls.get(index + 1)?;
        Some(response(302, Some(next), None, vec![]))
    };
    assert!(download_validated_image(urls[0], None, 4096, &fetch).is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 4, "original + 3 hops only");
}

#[test]
fn size_content_type_and_magic_are_enforced() {
    let big = response(200, None, Some("image/jpeg"), {
        let mut body = jpeg_body(4);
        body.resize(101, 0);
        body
    });
    let fetch = mock(vec![(START, big)]);
    assert!(
        download_validated_image(START, None, 100, &fetch).is_none(),
        "oversize body refused before cache/write"
    );

    let html = mock(vec![(
        START,
        response(200, None, Some("text/html"), jpeg_body(5)),
    )]);
    assert!(download_validated_image(START, None, 4096, &html).is_none());
    let json = mock(vec![(
        START,
        response(200, None, Some("application/json"), jpeg_body(5)),
    )]);
    assert!(download_validated_image(START, None, 4096, &json).is_none());

    let invalid = mock(vec![(
        START,
        response(200, None, Some("image/jpeg"), b"<html>".to_vec()),
    )]);
    assert!(download_validated_image(START, None, 4096, &invalid).is_none());

    let not_found = mock(vec![(
        START,
        response(404, None, Some("image/jpeg"), jpeg_body(6)),
    )]);
    assert!(download_validated_image(START, None, 4096, &not_found).is_none());
}

#[test]
fn transport_failure_is_a_clean_miss_not_a_panic() {
    let failed = |_: &str, _: u64| None;
    assert!(download_validated_image(START, None, 4096, &failed).is_none());

    // Unvalidated URL never reaches the transport at all.
    let calls = AtomicUsize::new(0);
    let never = |_: &str, _: u64| {
        calls.fetch_add(1, Ordering::SeqCst);
        Some(response(200, None, Some("image/jpeg"), jpeg_body(7)))
    };
    assert!(download_validated_image("http://example.com/x.jpg", None, 4096, &never).is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    // Credentials embedded in a URL are refused (no secret leak to
    // the transport, sidecar, or logs).
    assert!(download_validated_image(
        "https://user:pass@cdn.akamai.steamstatic.com/x.jpg",
        None,
        4096,
        &never
    )
    .is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}
