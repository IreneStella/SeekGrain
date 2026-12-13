use super::super::{self as model, ModelStatus};
use super::*;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::Arc,
};

fn state() -> ModelState {
    ModelState::new(ModelStatus::Verifying)
}

fn fixture() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    (listener, address)
}

fn receive(listener: &TcpListener) -> (std::net::TcpStream, String) {
    let (mut stream, _) = listener.accept().unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let mut headers = String::new();
    let mut reader = BufReader::new(&mut stream);
    while !headers.ends_with("\r\n\r\n") {
        assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
    }
    (stream, headers.to_lowercase())
}

#[test]
fn redirects_resolve_again_and_keep_range_and_identity() {
    let (listener, address) = fixture();
    let server = thread::spawn(move || {
        for (path, response) in [
            (
                "/file",
                "307 Temporary Redirect\r\nLocation: /blob?signature=mock\r\nContent-Length: 0\r\n\r\n",
            ),
            (
                "/blob?signature=mock",
                "206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\n\r\ndef",
            ),
        ] {
            let (mut stream, headers) = receive(&listener);
            assert!(headers.starts_with(&format!("get {path} http/1.1")));
            assert!(headers.contains("\r\nrange: bytes=3-\r\n"));
            assert!(headers.contains("\r\naccept-encoding: identity\r\n"));
            write!(stream, "HTTP/1.1 {response}").unwrap();
        }
    });
    let mut calls = vec![];
    let state = state();
    let mut response = request(&format!("{address}/file"), Some("bytes=3-"), &state, |url, s| {
        calls.push(url.path().to_string());
        route(url, s)
    })
    .unwrap();
    assert_eq!(calls, ["/file", "/blob"]);
    let mut body = Vec::new();
    response.body_mut().read_to_end(&mut body).unwrap();
    assert_eq!(body, b"def");
    server.join().unwrap();
}

#[test]
fn refuses_downgrades_untrusted_hosts_credentials_and_loops() {
    for bad in [
        "http://huggingface.co/file",
        "https://huggingface.co.invalid/file",
        "https://huggingface.co:8443/path",
        "https://user@huggingface.co/path",
        "https://127.0.0.1/",
    ] {
        assert!(matches!(
            check_target(&Url::parse(bad).unwrap()),
            Err(Failure::Stop("DOWNLOAD_REDIRECT"))
        ));
    }
    for (target, count) in [
        ("https://untrusted.invalid/?signature=mock", 1),
        ("/loop", REDIRECT_LIMIT + 1),
    ] {
        let (listener, address) = fixture();
        let server = thread::spawn(move || {
            for _ in 0..count {
                let (mut stream, _) = receive(&listener);
                write!(
                    stream,
                    "HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\n\r\n"
                )
                .unwrap();
            }
        });
        let mut hops = 0;
        let state = state();
        let result = request(&address, None, &state, |url, s| {
            hops += 1;
            assert_eq!(url.host_str(), Some("127.0.0.1"));
            route(url, s)
        });
        assert!(matches!(result, Err(Failure::Stop("DOWNLOAD_REDIRECT"))));
        assert_eq!(hops, count);
        server.join().unwrap();
    }
}

#[test]
fn connect_407_is_terminal_and_never_retries_direct() {
    let (listener, address) = fixture();
    let server = thread::spawn(move || {
        let (mut stream, headers) = receive(&listener);
        assert!(headers.starts_with("connect huggingface.co:443 http/1.1"));
        assert!(!headers.contains("authorization") && !headers.contains("signature"));
        write!(
            stream,
            "HTTP/1.1 407 Proxy Authentication Required\r\nContent-Length: 0\r\n\r\n"
        )
        .unwrap();
    });
    let s = state();
    let mut calls = 0;
    let result = model::with_retries(&s, || {
        request("https://huggingface.co/file?signature=mock", None, &s, |_, _| {
            calls += 1;
            Ok(Some(Proxy::new(&address).unwrap()))
        })
        .map(|_| ())
    });
    assert!(matches!(result, Err(Failure::Stop("DOWNLOAD_PROXY_AUTH"))));
    assert_eq!(calls, 1);
    server.join().unwrap();
}

#[test]
fn bad_partial_is_rejected_before_append() {
    let (listener, address) = fixture();
    let dir = std::env::temp_dir().join(crate::embed::secret());
    fs::create_dir(&dir).unwrap();
    let part = dir.join("model.part");
    fs::write(&part, b"abc").unwrap();
    let server = thread::spawn(move || {
        let (mut stream, headers) = receive(&listener);
        assert!(headers.contains("range: bytes=3-"));
        write!(
            stream,
            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-2/6\r\nContent-Length: 3\r\n\r\nabc"
        )
        .unwrap();
    });
    assert!(matches!(
        model::try_download(&address, &part, 6, 0, 6, &state()),
        Err(Failure::Stop("DOWNLOAD_RANGE"))
    ));
    assert_eq!(fs::read(&part).unwrap(), b"abc");
    fs::remove_dir_all(dir).unwrap();
    server.join().unwrap();
}

#[test]
fn stalled_headers_time_out_and_cancellation_interrupts_an_active_body() {
    let (listener, address) = fixture();
    let server = thread::spawn(move || {
        let (_stream, _) = receive(&listener);
        thread::sleep(Duration::from_millis(600));
    });
    let slow = client(None, Duration::from_millis(120))
        .get(address)
        .call()
        .unwrap_err();
    assert!(matches!(
        request_failure(slow, false),
        Failure::Network("DOWNLOAD_TIMEOUT")
    ));
    server.join().unwrap();

    let (listener, address) = fixture();
    let dir = std::env::temp_dir().join(crate::embed::secret());
    fs::create_dir(&dir).unwrap();
    let part = dir.join("test.part");
    let s = Arc::new(state());
    let worker = thread::spawn({
        let s = s.clone();
        let part = part.clone();
        move || model::with_retries(&s, || model::try_download(&address, &part, 6, 0, 6, &s))
    });
    let (mut stream, _) = receive(&listener);
    write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nabc").unwrap();
    let wait = Instant::now();
    while !matches!(s.get(), ModelStatus::Downloading { done: 3, total: 6 }) {
        assert!(wait.elapsed() < Duration::from_secs(3));
        thread::sleep(Duration::from_millis(10));
    }
    let now = Instant::now();
    s.cancel();
    assert!(matches!(worker.join().unwrap(),Err(Failure::Final(why)) if why=="Download cancelled"));
    println!(
        "stalled body: cancel to transfer return {} ms, retained bytes=3",
        now.elapsed().as_millis()
    );
    assert!(now.elapsed() < Duration::from_secs(2));
    assert_eq!(fs::read(&part).unwrap(), b"abc");
    drop(stream);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn packed_retries_at_frame_boundary_and_checks_sha256() {
    use model::testing::{Behaviour, content, files, server};
    let data = content(10, 6000);
    let chunks: Vec<_> = data
        .chunks(4096)
        .map(|chunk| zstd::encode_all(chunk, 1).unwrap())
        .collect();
    let first = chunks[0].len();
    let sizes: Vec<_> = chunks.iter().map(|c| c.len() as u64).collect();
    let mut files = files(&[("sample.gguf", &data)]);
    files[0].packed = Some(model::Packed {
        piece: 4096,
        sizes: Box::leak(sizes.into_boxed_slice()),
    });
    let (address, ranges, requests) = server(
        vec![("sample.gguf.zst".into(), chunks.concat())],
        Behaviour {
            cut_first_after: Some(first + 10),
            ..Default::default()
        },
    );
    let dir = std::env::temp_dir().join(crate::embed::secret());
    let group = model::Group {
        dir: dir.clone(),
        files,
        sources: model::Sources {
            packed: Some(address),
            plain: String::new(),
        },
        optional: false,
    };
    let s = state();
    model::ensure_authorized(std::slice::from_ref(&group), &s, true).unwrap();
    assert_eq!(requests.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(*ranges.lock().unwrap(), [format!("sample.gguf.zst from {first}")]);
    assert_eq!(fs::read(dir.join("sample.gguf")).unwrap(), data);
    assert_eq!(model::verified_hash(&dir, &group.files[0]), Some(group.files[0].sha256));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn range_ignored_restarts_cleanly_with_retryable_http_status() {
    use model::testing::{Behaviour, content, files, server};
    let data = content(6, 1000);
    let files = files(&[("sample.gguf", &data)]);
    let (address, _, requests) = server(
        vec![("sample.gguf".into(), data.clone())],
        Behaviour {
            no_ranges: true,
            busy_first: 1,
            ..Default::default()
        },
    );
    let dir = std::env::temp_dir().join(crate::embed::secret());
    fs::create_dir(&dir).unwrap();
    fs::write(model::part_path(&dir, &files[0]), b"wrong").unwrap();
    model::ensure(&dir, &files, &model::Sources::plain(&address), &state()).unwrap();
    assert_eq!(requests.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(fs::read(dir.join("sample.gguf")).unwrap(), data);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cancel_while_waiting_for_headers_never_starts_a_retry() {
    let (listener, address) = fixture();
    let s = Arc::new(state());
    let worker = thread::spawn({
        let s = s.clone();
        move || model::with_retries(&s, || get(&address, 0, 10, &s).map(|_| ()))
    });
    let (stream, _) = receive(&listener);
    let now = Instant::now();
    s.cancel();
    assert!(matches!(worker.join().unwrap(),Err(Failure::Final(why)) if why=="Download cancelled"));
    println!(
        "stalled headers: cancel to transfer return {} ms",
        now.elapsed().as_millis()
    );
    assert!(now.elapsed() < Duration::from_secs(2));
    listener.set_nonblocking(true).unwrap();
    assert_eq!(listener.accept().unwrap_err().kind(), io::ErrorKind::WouldBlock);
    drop(stream);
}
