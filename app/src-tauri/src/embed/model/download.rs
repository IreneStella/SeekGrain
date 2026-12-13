//! Only for approved model transfers. The local inference client in llama.rs never uses this resolver.
use super::{Failure, ModelState, lock};
use std::{
    io::{self, Cursor, Read},
    sync::mpsc::{Receiver, RecvTimeoutError, sync_channel},
    thread,
    time::{Duration, Instant},
};
use tauri::Url;
use ureq::{Agent, Body, Proxy, ProxyProtocol, http::Response};
use windows::{
    Foundation::Uri,
    Networking::Connectivity::NetworkInformation,
    Win32::System::Environment::GetEnvironmentVariableW,
    core::{HSTRING, w},
};

const CONNECT: Duration = Duration::from_secs(15);
const SILENCE: Duration = Duration::from_secs(30);
const REDIRECT_LIMIT: usize = 6;
const REDIRECT: Failure = Failure::Stop("DOWNLOAD_REDIRECT");
const CONFIG: Failure = Failure::Stop("DOWNLOAD_PROXY_CONFIG");

fn check_target(url: &Url) -> Result<(), Failure> {
    if !url.username().is_empty() || url.password().is_some() {
        return Err(REDIRECT);
    }
    #[cfg(test)]
    if url.scheme() == "http" && url.host_str() == Some("127.0.0.1") {
        return Ok(());
    }
    // No custom URL, mirror, user repository, arbitrary port, or downgrade.
    if url.scheme() == "https"
        && url.port().is_none()
        && matches!(
            url.host_str(),
            Some(
                "huggingface.co"
                    | "cas-bridge.xethub.hf.co"
                    | "cdn-lfs.huggingface.co"
                    | "cdn-lfs.hf.co"
                    | "cdn-lfs-us-1.hf.co"
                    | "cdn-lfs-eu-1.hf.co"
                    | "us.aws.cdn.hf.co"
            )
        )
    {
        Ok(())
    } else {
        Err(REDIRECT)
    }
}

fn system_proxy(url: &Url, state: &ModelState) -> Result<Option<Proxy>, Failure> {
    // Let Windows apply per-scheme settings, bypass lists and automatic configuration for this URI.
    // Only use the endpoint needed by CONNECT. Do not obtain credentials or log the proxy/PAC.
    let uri = Uri::CreateUri(&HSTRING::from(url.as_str())).map_err(|_| REDIRECT)?;
    let lookup = NetworkInformation::GetProxyConfigurationAsync(&uri).map_err(|_| CONFIG)?;
    let start = Instant::now();
    while lookup.Status().map_err(|_| CONFIG)?.0 == 0 {
        // AsyncStatus::Started
        if state.check_cancel().is_err() || start.elapsed() >= CONNECT {
            let _ = lookup.Cancel();
            state.check_cancel().map_err(Failure::Final)?;
            return Err(Failure::Network("DOWNLOAD_PROXY_TIMEOUT"));
        }
        thread::sleep(Duration::from_millis(25));
    }
    let config = lookup.GetResults().map_err(|_| CONFIG)?;
    let proxies = config.ProxyUris().map_err(|_| CONFIG)?;
    if proxies.Size().map_err(|_| CONFIG)? == 0 {
        return if config.CanConnectDirectly().map_err(|_| CONFIG)? {
            Ok(None)
        } else {
            Err(CONFIG)
        };
    }
    // Use the first candidate only. Never turn a failed or unsupported proxy into DIRECT.
    let first = proxies.GetAt(0).map_err(|_| CONFIG)?;
    let protocol = match first.SchemeName().map_err(|_| CONFIG)?.to_string_lossy().as_str() {
        "http" => ProxyProtocol::Http,
        "https" => ProxyProtocol::Https,
        _ => return Err(CONFIG),
    };
    let host = first.Host().map_err(|_| CONFIG)?.to_string_lossy();
    let port = u16::try_from(first.Port().map_err(|_| CONFIG)?).map_err(|_| CONFIG)?;
    if host.is_empty() || port == 0 {
        return Err(CONFIG);
    }
    let proxy = Proxy::builder(protocol)
        .host(&host)
        .port(port)
        .build()
        .map_err(|_| CONFIG)?;
    Ok(Some(proxy))
}

fn route(url: &Url, state: &ModelState) -> Result<Option<Proxy>, Failure> {
    #[cfg(test)]
    if url.host_str() == Some("127.0.0.1") {
        return Ok(None);
    }
    // Preserve ureq's process-level overrides and NO_PROXY. The locked default features do
    // not read Windows settings. An invalid explicit override must not degrade to direct.
    if let Some(proxy) = Proxy::try_from_env() {
        let uri = url.as_str().parse().map_err(|_| REDIRECT)?;
        if proxy.is_no_proxy(&uri) {
            return Ok(None);
        }
        if !matches!(proxy.protocol(), ProxyProtocol::Http | ProxyProtocol::Https)
            || proxy.host().is_empty()
            || proxy.port() == 0
        {
            return Err(CONFIG);
        }
        return Ok(Some(proxy));
    }
    // A null output buffer queries the required size only (including the terminator).
    if [w!("ALL_PROXY"), w!("HTTPS_PROXY"), w!("HTTP_PROXY")]
        .iter()
        .any(|name| unsafe { GetEnvironmentVariableW(*name, None) } > 1)
    {
        return Err(CONFIG);
    }
    system_proxy(url, state)
}

fn client(proxy: Option<Proxy>, silence: Duration) -> Agent {
    Agent::config_builder()
        .proxy(proxy)
        .max_redirects(0)
        .timeout_resolve(Some(CONNECT))
        .timeout_connect(Some(CONNECT))
        .timeout_send_request(Some(CONNECT))
        .timeout_recv_response(Some(silence))
        .timeout_per_read(Some(silence))
        .timeout_per_write(Some(CONNECT))
        .http_status_as_error(false)
        .build()
        .into()
}

fn request_failure(error: ureq::Error, proxied: bool) -> Failure {
    use ureq::Error::*;
    match error {
        ConnectProxyFailed(reason) if reason.contains("407/") => Failure::Stop("DOWNLOAD_PROXY_AUTH"),
        Tls(_) | TlsRequired | Rustls(_) => Failure::Stop("DOWNLOAD_TLS"),
        Io(ref e) if e.kind() == io::ErrorKind::InvalidData => Failure::Stop("DOWNLOAD_TLS"),
        Timeout(_) => Failure::Network(if proxied {
            "DOWNLOAD_PROXY_TIMEOUT"
        } else {
            "DOWNLOAD_TIMEOUT"
        }),
        Io(ref e) if e.kind() == io::ErrorKind::TimedOut => Failure::Network(if proxied {
            "DOWNLOAD_PROXY_TIMEOUT"
        } else {
            "DOWNLOAD_TIMEOUT"
        }),
        _ if proxied => Failure::Network("DOWNLOAD_PROXY_CONNECT"),
        _ => Failure::Network("DOWNLOAD_CONNECT"),
    }
}

pub(super) fn read_failure(error: io::Error) -> Failure {
    let timeout = error.kind() == io::ErrorKind::TimedOut
        || matches!(
            error.get_ref().and_then(|e| e.downcast_ref::<ureq::Error>()),
            Some(ureq::Error::Timeout(_))
        );
    Failure::Again(
        if timeout {
            "DOWNLOAD_TIMEOUT"
        } else {
            "DOWNLOAD_INTERRUPTED"
        }
        .into(),
    )
}

// A pending Winsock read can outlive Agent::shutdown(). Only this worker owns the
// HTTP request and body. It has no file handles, retry logic or redirect authority.
// The consumer stops on cancellation without waiting for the 30s network deadline.
fn receive<T>(rx: &Receiver<T>, state: &ModelState) -> io::Result<T> {
    loop {
        if state.check_cancel().is_err() {
            return Err(io::Error::other("Download cancelled"));
        }
        match rx.recv_timeout(super::PROGRESS_EVERY) {
            Ok(value) => return Ok(value),
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Err(io::ErrorKind::UnexpectedEof.into()),
        }
    }
}

struct Stream<'a> {
    state: &'a ModelState,
    chunks: Receiver<io::Result<Vec<u8>>>,
    current: Cursor<Vec<u8>>,
    ended: bool,
}

impl Read for Stream<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if !self.ended && !buf.is_empty() && self.current.position() as usize == self.current.get_ref().len() {
            self.current = Cursor::new(receive(&self.chunks, self.state)??);
            self.ended = self.current.get_ref().is_empty();
        }
        self.current.read(buf)
    }
}

fn exchange(
    state: &ModelState,
    send: impl FnOnce() -> Result<Response<Body>, ureq::Error> + Send + 'static,
    proxied: bool,
) -> Result<Response<Stream<'_>>, Failure> {
    let (head, headers) = sync_channel(0);
    let (tx, chunks) = sync_channel(2);
    thread::Builder::new()
        .name("model-http".into())
        .spawn(move || {
            let response = match send() {
                Ok(response) => response,
                Err(error) => {
                    let _ = head.send(Err(request_failure(error, proxied)));
                    return;
                }
            };
            let download = matches!(response.status().as_u16(), 200 | 206);
            let (parts, body) = response.into_parts();
            if head.send(Ok(parts)).is_err() || !download {
                return;
            }
            let mut reader = body.into_reader();
            let mut buf = vec![0; 64 * 1024];
            loop {
                let result = reader.read(&mut buf);
                let done = !matches!(result, Ok(n) if n > 0);
                if tx.send(result.map(|n| buf[..n].to_vec())).is_err() || done {
                    return;
                }
            }
        })
        .map_err(|_| Failure::Stop("DOWNLOAD_CONNECT"))?;
    let parts = receive(&headers, state).map_err(read_failure)??;
    Ok(Response::from_parts(
        parts,
        Stream {
            state,
            chunks,
            current: Cursor::default(),
            ended: false,
        },
    ))
}

fn request<'a>(
    address: &str,
    range: Option<&str>,
    state: &'a ModelState,
    mut resolve: impl FnMut(&Url, &ModelState) -> Result<Option<Proxy>, Failure>,
) -> Result<Response<Stream<'a>>, Failure> {
    let mut url = Url::parse(address).map_err(|_| REDIRECT)?;
    for hop in 0..=REDIRECT_LIMIT {
        url.set_fragment(None);
        check_target(&url)?;
        state.check_cancel().map_err(Failure::Final)?;
        let proxy = resolve(&url, state)?;
        let proxied = proxy.is_some();
        let agent = client(proxy, SILENCE);
        *lock(&state.active_download) = Some(agent.clone());
        state.check_cancel().map_err(Failure::Final)?;
        let mut req = agent.get(url.as_str()).header("Accept-Encoding", "identity");
        if let Some(range) = range {
            req = req.header("Range", range);
        }
        let response = exchange(state, move || req.call(), proxied)?;
        let status = response.status().as_u16();
        if status == 407 {
            return Err(Failure::Stop("DOWNLOAD_PROXY_AUTH"));
        }
        if !response.status().is_redirection() {
            return Ok(response);
        }
        if hop == REDIRECT_LIMIT || !matches!(status, 301 | 302 | 303 | 307 | 308) {
            return Err(REDIRECT);
        }
        let location = response
            .headers()
            .get("location")
            .and_then(|s| s.to_str().ok())
            .ok_or(REDIRECT)?;
        url = url.join(location).map_err(|_| REDIRECT)?;
    }
    Err(REDIRECT)
}

pub(super) fn get<'a>(
    address: &str,
    start: u64,
    bytes: u64,
    state: &'a ModelState,
) -> Result<(u16, impl Read + 'a), Failure> {
    let range = (start > 0).then(|| format!("bytes={start}-"));
    let response = request(address, range.as_deref(), state, route)?;
    if response.status().as_u16() == 206 {
        let expected = format!("bytes {start}-{}/{bytes}", bytes - 1);
        let actual = response.headers().get("content-range").and_then(|s| s.to_str().ok());
        if start == 0 || !actual.is_some_and(|s| s.eq_ignore_ascii_case(&expected)) {
            return Err(Failure::Stop("DOWNLOAD_RANGE"));
        }
    }
    Ok((response.status().as_u16(), response.into_body()))
}

#[cfg(test)]
mod tests;
