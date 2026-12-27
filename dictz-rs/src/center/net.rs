//! HTTP for the Dictionary Center (ureq) — the same requests as the Python
//! edition (`dictz/center/net.py`): user agent `dictz/<version>`, the
//! source's sign-in, a proxy from the settings (`center.proxy`: empty = the
//! system's, `none` = direct, else `http://host:port`), resumable downloads.

use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use super::sources::Source;
use super::util::{base64, urljoin};

/// A request failed; `status` is the HTTP status (0 = no answer).
#[derive(Debug, Clone)]
pub struct NetError {
    /// What went wrong.
    pub message: String,
    /// HTTP status.
    pub status: u16,
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// The user stopped a download (the partial file stays, to resume).
#[derive(Debug, Clone)]
pub struct Cancelled;

/// What a download ended with.
#[derive(Debug)]
pub enum DownloadError {
    /// Network / server.
    Net(NetError),
    /// Stopped.
    Cancelled,
}

/// The user agent.
pub fn user_agent() -> String {
    format!(
        "dictz/{} (+https://github.com/bayramkotan/dictz)",
        crate::VERSION
    )
}

/// The headers a source's sign-in adds.
pub fn auth_headers(src: &Source, password: &str, token: &str) -> Vec<(String, String)> {
    match src.auth.as_str() {
        "basic" if !src.user.is_empty() || !password.is_empty() => vec![(
            "Authorization".into(),
            format!(
                "Basic {}",
                base64(format!("{}:{}", src.user, password).as_bytes())
            ),
        )],
        "bearer" if !token.is_empty() => {
            vec![("Authorization".into(), format!("Bearer {}", token))]
        }
        "header" if !src.user.is_empty() && !token.is_empty() => {
            vec![(src.user.clone(), token.to_string())]
        }
        _ => vec![],
    }
}

/// The path of a `file:` link as text — the same rules as the Python
/// edition's `local_path_text`: `file:///home/x`, `file:/home/x`,
/// `file://localhost/x` → `/home/x`; `file:///C:/x`, `file://C:/x`,
/// `file://C:\x`, `file:C:\x`, `file:///C|/x` → `C:/x` (`C:\x` with
/// `windows`); `file://host/share/x` → `//host/share/x`. Query and fragment
/// are dropped, `%xx` decoded. `None` for other links.
pub fn local_path_text(url: &str, windows: bool) -> Option<String> {
    if url.len() < 5 || !url.is_char_boundary(5) || !url[..5].eq_ignore_ascii_case("file:") {
        return None;
    }
    let rest = &url[5..];
    let rest = rest.split('#').next().unwrap_or("");
    let rest = rest.split('?').next().unwrap_or("");
    let drive = |t: &str| {
        let b = t.as_bytes();
        b.len() >= 2 && b[0].is_ascii_alphabetic() && (b[1] == b':' || b[1] == b'|')
    };
    let path = match rest.strip_prefix("//") {
        Some(r) if r.starts_with('/') || drive(r) => r.to_string(),
        Some(r) => {
            let (host, tail) = r.split_once('/').unwrap_or((r, ""));
            if host.is_empty() || host.eq_ignore_ascii_case("localhost") {
                format!("/{}", tail)
            } else {
                format!("//{}/{}", host, tail)
            }
        }
        None => rest.to_string(),
    };
    let mut path = crate::center::util::unquote(&path);
    if path.len() >= 3 && (path.starts_with('/') || path.starts_with('\\')) && drive(&path[1..]) {
        path.remove(0);
    }
    if drive(&path) && path.as_bytes()[1] == b'|' {
        path.replace_range(1..2, ":");
    }
    if windows {
        path = path.replace('/', "\\");
    }
    Some(path)
}

/// [`local_path_text`] as a path on this system.
pub fn local_path(url: &str) -> Option<std::path::PathBuf> {
    local_path_text(url, cfg!(windows)).map(std::path::PathBuf::from)
}

/// The host of an address, lower case; "" when there is none. A name that
/// merely stands somewhere in an address is not its host.
pub fn host_of(url: &str) -> String {
    let Some((_, rest)) = url.trim().split_once("://") else {
        return String::new();
    };
    let at = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let at = at.rsplit('@').next().unwrap_or("");
    let host = match at.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => at.split(':').next().unwrap_or(""),
    };
    host.trim_end_matches('.').to_lowercase()
}

/// Is `url` an address of `name` or of a name under it (`en.wikipedia.org`
/// of `wikipedia.org`)?
pub fn is_host(url: &str, name: &str) -> bool {
    let h = host_of(url);
    h == name || h.strip_suffix(name).is_some_and(|p| p.ends_with('.'))
}

/// `https://host:port` of an address, to see whether a redirect leaves it.
fn origin(url: &str) -> String {
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let at = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let at = at.rsplit('@').next().unwrap_or("");
    format!("{scheme}://{at}").to_lowercase()
}

/// Headers that may follow a redirect to another server; everything else may
/// be a source's sign-in.
const KEEP: [&str; 3] = ["user-agent", "range", "accept"];

/// Anything adapters can read through (tests answer from files).
pub trait Fetch: Sync {
    /// `method url` with headers; the body.
    fn request(
        &self,
        method: &str,
        url: &str,
        body: Option<&[u8]>,
        headers: &[(String, String)],
    ) -> Result<Vec<u8>, NetError>;

    /// GET.
    fn get(&self, url: &str, headers: &[(String, String)]) -> Result<Vec<u8>, NetError> {
        self.request("GET", url, None, headers)
    }
}

/// How long to wait so that `got` bytes in `seconds` stay under `limit` KB per
/// second (0 = no limit).
pub fn pause(got: u64, seconds: f64, limit: u64) -> f64 {
    if limit == 0 {
        return 0.0;
    }
    (got as f64 / (limit as f64 * 1024.0) - seconds).max(0.0)
}

/// The real client.
pub struct Http {
    agent: ureq::Agent,
    /// KB per second and download, 0 = no limit (0.4.4).
    pub limit: u64,
    /// Extra headers on every request.
    pub headers: Vec<(String, String)>,
}

impl Http {
    /// `timeout` seconds; `proxy` as in the setting.
    pub fn new(timeout: f64, proxy: &str) -> Self {
        let mut b = crate::tls::agent_builder()
            .timeout_connect(Duration::from_secs_f64(timeout.max(1.0)))
            .timeout_read(Duration::from_secs_f64(timeout.max(1.0)))
            .redirects(0) // followed by `send`
            .user_agent(&user_agent());
        let p = proxy.trim();
        if p == "none" {
            b = b.try_proxy_from_env(false);
        } else if !p.is_empty() {
            if let Ok(px) = ureq::Proxy::new(p) {
                b = b.proxy(px);
            }
        } else {
            b = b.try_proxy_from_env(true);
        }
        Self {
            agent: b.build(),
            limit: 0,
            headers: vec![],
        }
    }

    /// With a speed limit for downloads (`center.speed_limit`).
    pub fn limited(mut self, kb: i64) -> Self {
        self.limit = kb.max(0) as u64;
        self
    }

    /// One request with its redirects. ureq follows them itself too, but it
    /// carries every header except `Authorization` to the next server; a
    /// source may sign in with a header of another name.
    fn send(
        &self,
        method: &str,
        url: &str,
        body: Option<&[u8]>,
        headers: &[(String, String)],
    ) -> Result<ureq::Response, Box<ureq::Error>> {
        let mut method = method.to_string();
        let mut url = url.to_string();
        let mut body = body;
        let mut own = true;
        for _ in 0..8 {
            let r = self.req(&method, &url, headers, own);
            let resp = match body {
                Some(b) => r.send_bytes(b),
                None => r.call(),
            }?;
            let status = resp.status();
            let Some(next) = resp.header("location").map(|l| urljoin(&url, l)) else {
                return Ok(resp);
            };
            let simple = matches!(method.as_str(), "GET" | "HEAD");
            match status {
                301..=303 => {
                    if !simple {
                        method = "GET".into();
                    }
                    body = None;
                }
                307 | 308 if simple => {}
                _ => return Ok(resp),
            }
            own = own && origin(&next) == origin(&url);
            url = next;
        }
        // the ninth address: an answer, or the server sends us in circles
        let resp = self.req(&method, &url, headers, own).call()?;
        match resp.status() {
            code @ 300..=399 => Err(Box::new(ureq::Error::Status(code, resp))),
            _ => Ok(resp),
        }
    }

    fn req(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        own: bool,
    ) -> ureq::Request {
        let mut r = self.agent.request(method, url);
        let mut has_auth = false;
        for (k, v) in self.headers.iter().chain(headers.iter()) {
            if !own && !KEEP.contains(&k.to_lowercase().as_str()) {
                continue; // another server: no sign-in
            }
            if k.eq_ignore_ascii_case("authorization") {
                has_auth = true;
            }
            r = r.set(k, v);
        }
        // only GitHub itself gets it, and only over https
        if url.to_lowercase().starts_with("https://")
            && host_of(url) == "api.github.com"
            && !has_auth
        {
            if let Ok(t) = std::env::var("GITHUB_TOKEN") {
                if !t.is_empty() {
                    r = r.set("Authorization", &format!("Bearer {}", t)); // more requests per hour
                }
            }
        }
        r
    }

    /// Download `url` into `part`, continuing a partial file (`Range`).
    pub fn download(
        &self,
        url: &str,
        part: &Path,
        headers: &[(String, String)],
        progress: &mut dyn FnMut(u64, u64),
        cancelled: &dyn Fn() -> bool,
    ) -> Result<u64, DownloadError> {
        let net = |m: String, s: u16| {
            DownloadError::Net(NetError {
                message: m,
                status: s,
            })
        };
        if let Some(d) = part.parent() {
            let _ = fs::create_dir_all(d);
        }
        let mut have = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
        let mut h = headers.to_vec();
        if have > 0 {
            h.push(("Range".into(), format!("bytes={}-", have)));
        }
        let resp = match self.send("GET", url, None, &h).map_err(|e| *e) {
            Ok(r) => r,
            Err(ureq::Error::Status(416, _)) if have > 0 => return Ok(have),
            Err(ureq::Error::Status(code, r)) => {
                return Err(net(
                    format!("HTTP {} {}: {}", code, r.status_text(), url),
                    code,
                ))
            }
            Err(e) => return Err(net(transport_message(&e.to_string(), url), 0)),
        };
        if have > 0 && resp.status() != 206 {
            have = 0; // the server ignored Range: start again
        }
        let total = resp
            .header("Content-Length")
            .and_then(|v| v.parse::<u64>().ok())
            .map(|n| n + have)
            .unwrap_or(0);
        let mut f = if have > 0 {
            fs::OpenOptions::new().append(true).open(part)
        } else {
            fs::File::create(part)
        }
        .map_err(|e| net(format!("{}: {}", e, part.display()), 0))?;
        let mut rd = resp.into_reader();
        let mut buf = vec![0u8; 256 * 1024];
        let mut done = have;
        let start = std::time::Instant::now();
        loop {
            if cancelled() {
                return Err(DownloadError::Cancelled);
            }
            let n = rd
                .read(&mut buf)
                .map_err(|e| net(format!("{}: {}", e, url), 0))?;
            if n == 0 {
                break;
            }
            f.write_all(&buf[..n])
                .map_err(|e| net(format!("{}: {}", e, part.display()), 0))?;
            done += n as u64;
            progress(done, total);
            let mut wait = pause(done - have, start.elapsed().as_secs_f64(), self.limit);
            while wait > 0.0 && !cancelled() {
                std::thread::sleep(Duration::from_secs_f64(wait.min(0.2)));
                wait -= 0.2;
            }
        }
        if total > 0 && done < total {
            return Err(net(
                format!("incomplete download ({} of {} bytes): {}", done, total, url),
                0,
            ));
        }
        Ok(done)
    }
}

impl Fetch for Http {
    fn request(
        &self,
        method: &str,
        url: &str,
        body: Option<&[u8]>,
        headers: &[(String, String)],
    ) -> Result<Vec<u8>, NetError> {
        if let Some(p) = local_path(url) {
            // file: links (a catalog on this computer), as urllib reads them
            return fs::read(&p).map_err(|e| NetError {
                message: format!("{}: {}", e, p.display()),
                status: 0,
            });
        }
        match self.send(method, url, body, headers).map_err(|e| *e) {
            Ok(resp) => {
                let mut out = Vec::new();
                resp.into_reader()
                    .take(512 * 1024 * 1024)
                    .read_to_end(&mut out)
                    .map_err(|e| NetError {
                        message: format!("{}: {}", e, url),
                        status: 0,
                    })?;
                Ok(out)
            }
            Err(ureq::Error::Status(code, r)) => Err(NetError {
                message: format!("HTTP {} {}: {}", code, r.status_text(), url),
                status: code,
            }),
            Err(e) => Err(NetError {
                message: transport_message(&e.to_string(), url),
                status: 0,
            }),
        }
    }
}

/// `error: url` — without the link twice (ureq's own text starts with it).
fn transport_message(err: &str, url: &str) -> String {
    let e = err
        .strip_prefix(url)
        .map(|s| s.trim_start_matches(':').trim())
        .unwrap_or(err);
    format!("{}: {}", e, url)
}
