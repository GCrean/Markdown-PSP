//! Preview Server Protocol (PSP) v0.1.0 server: JSON-RPC 2.0 over
//! `Content-Length` framing on stdio or TCP loopback.
use crate::renderer::{self, png::PngRenderer, HtmlOptions, RenderError, Theme};
use base64::Engine as _;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, OnceCell};
use tokio::task::AbortHandle;

pub const PSP_VERSION: &str = "0.1.0";
const MAX_MESSAGE_BYTES: usize = 64 * 1024 * 1024;
const DEFAULT_MAX_INLINE: u64 = 262_144;

// JSON-RPC / LSP error codes (the PSP spec defines none of its own).
pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const INTERNAL_ERROR: i64 = -32603;
pub const SERVER_NOT_INITIALIZED: i64 = -32002;
pub const CONTENT_MODIFIED: i64 = -32801;
pub const REQUEST_CANCELLED: i64 = -32800;

#[derive(Debug, thiserror::Error)]
pub enum PspError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("malformed frame: {0}")]
    Frame(String),
}

// ---------------------------------------------------------------- framing

/// Read one framed message. `Ok(None)` on clean EOF.
pub async fn read_message<R: AsyncBufRead + Unpin>(r: &mut R) -> Result<Option<Vec<u8>>, PspError> {
    let mut len: Option<usize> = None;
    let mut line = String::new();
    let mut first = true;
    loop {
        line.clear();
        if r.read_line(&mut line).await? == 0 {
            return if first { Ok(None) } else { Err(PspError::Frame("EOF in header".into())) };
        }
        first = false;
        let l = line.trim_end_matches(['\r', '\n']);
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                len = Some(v.trim().parse().map_err(|_| PspError::Frame(format!("bad Content-Length '{v}'")))?);
            }
        }
    }
    let len = len.ok_or_else(|| PspError::Frame("missing Content-Length".into()))?;
    if len > MAX_MESSAGE_BYTES {
        return Err(PspError::Frame(format!("message too large ({len} bytes)")));
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body).await?;
    Ok(Some(body))
}

pub async fn write_message<W: AsyncWrite + Unpin>(w: &mut W, msg: &Value) -> Result<(), PspError> {
    let body = serde_json::to_vec(msg).map_err(|e| PspError::Frame(e.to_string()))?;
    w.write_all(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes()).await?;
    w.write_all(&body).await?;
    w.flush().await?;
    Ok(())
}

// ---------------------------------------------------------------- engine

/// Shared rendering resources (one lazily-launched browser for all sessions).
pub struct Engine {
    chrome: Option<PathBuf>,
    png: OnceCell<PngRenderer>,
}

impl Engine {
    pub fn new(chrome: Option<PathBuf>) -> Self {
        Self { chrome, png: OnceCell::new() }
    }

    async fn browser(&self) -> Result<&PngRenderer, RenderError> {
        self.png.get_or_try_init(|| PngRenderer::launch(self.chrome.as_deref())).await
    }

    pub async fn shutdown(mut self) {
        if let Some(r) = self.png.take() {
            r.shutdown().await;
        }
    }
}

// ---------------------------------------------------------------- session

#[derive(Clone, Debug)]
struct Viewport {
    width: u32,
    height: u32,
    scale: f64,
    theme: String,
}

impl Default for Viewport {
    fn default() -> Self {
        Self { width: 800, height: 600, scale: 1.0, theme: "light".into() }
    }
}

impl Viewport {
    fn merge(&mut self, v: &Value) {
        if let Some(w) = v.get("width").and_then(Value::as_u64) {
            self.width = w.clamp(1, 16384) as u32;
        }
        if let Some(h) = v.get("height").and_then(Value::as_u64) {
            self.height = h.clamp(1, 1 << 20) as u32;
        }
        if let Some(s) = v.get("scale").and_then(Value::as_f64) {
            if s > 0.0 && s <= 8.0 {
                self.scale = s;
            }
        }
        if let Some(t) = v.get("theme").and_then(Value::as_str) {
            self.theme = t.to_string();
        }
    }
    fn to_json(&self) -> Value {
        json!({"width": self.width, "height": self.height, "scale": self.scale, "theme": self.theme})
    }
}

#[derive(Clone, Debug)]
struct Target {
    id: String,
    uri: String,
    text: Option<String>,
    revision: u64,
    viewport: Viewport,
}

impl Target {
    fn descriptor(&self) -> Value {
        let name = self.uri.rsplit('/').next().unwrap_or(&self.uri);
        json!({
            "id": self.id,
            "displayName": name,
            "sourceUri": self.uri,
            "supportedFormats": ["html", "png"],
            "viewport": self.viewport.to_json(),
        })
    }
}

#[derive(Default)]
struct ClientCaps {
    formats: Vec<String>,
    transports: Vec<String>,
    allow_scripts: bool,
    max_inline: u64,
}

#[derive(Default)]
struct State {
    initialize_seen: bool,
    ready: bool,
    shutdown: bool,
    root: Option<String>,
    caps: ClientCaps,
    targets: HashMap<String, Target>,
    root_dir: Option<PathBuf>,
}

struct Session {
    engine: Arc<Engine>,
    state: Mutex<State>,
    inflight: Mutex<HashMap<String, AbortHandle>>,
    out: mpsc::UnboundedSender<Value>,
}

type RpcResult = Result<Value, (i64, String)>;

fn rpc_err(code: i64, msg: impl Into<String>) -> (i64, String) {
    (code, msg.into())
}

fn target_id_for(uri: &str) -> String {
    format!("psp://target/{uri}")
}

fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    url::Url::parse(uri).ok().filter(|u| u.scheme() == "file").and_then(|u| u.to_file_path().ok())
}

fn is_markdown(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref(),
        Some("md" | "markdown" | "mdown")
    )
}

fn str_list(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default()
}

impl Session {
    fn send(&self, v: Value) {
        let _ = self.out.send(v);
    }
    fn notify(&self, method: &str, params: Value) {
        self.send(json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }
    fn respond(&self, id: &Value, r: RpcResult) {
        let msg = match r {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err((code, message)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}),
        };
        self.send(msg);
    }
    fn log(&self, kind: u8, message: String) {
        self.notify("preview/logMessage", json!({"type": kind, "message": message}));
    }
    fn diagnostics(&self, t: &Target, revision: u64, diags: Vec<Value>) {
        self.notify(
            "preview/publishDiagnostics",
            json!({"uri": t.uri, "targetId": t.id, "revision": revision, "diagnostics": diags}),
        );
    }

    /// Handle one decoded message. Returns `Some(exit_code)` on `preview/exit`.
    fn dispatch(self: &Arc<Self>, msg: Value) -> Option<i32> {
        let method = msg.get("method").and_then(Value::as_str).map(String::from);
        let id = msg.get("id").cloned();
        let params = msg.get("params").cloned().unwrap_or(Value::Null);

        let Some(method) = method else {
            if let Some(id) = id {
                self.respond(&id, Err(rpc_err(INVALID_REQUEST, "missing method")));
            }
            return None;
        };

        match (method.as_str(), id) {
            ("preview/exit", None) => {
                return Some(if self.state.lock().unwrap().shutdown { 0 } else { 1 });
            }
            ("$/cancelRequest", None) => {
                if let Some(cid) = params.get("id") {
                    let key = cid.to_string();
                    let handle = self.inflight.lock().unwrap().remove(&key);
                    if let Some(h) = handle {
                        h.abort();
                        self.respond(cid, Err(rpc_err(REQUEST_CANCELLED, "request cancelled")));
                    }
                }
            }
            ("preview/initialized", None) => {
                let mut st = self.state.lock().unwrap();
                if st.initialize_seen {
                    st.ready = true;
                }
            }
            ("preview/didChange", None) => {
                if let Err((_, m)) = self.did_change(&params) {
                    self.log(2, format!("didChange ignored: {m}"));
                }
            }
            (_, None) => {} // unknown notifications are ignored
            ("preview/render", Some(id)) => {
                // Rendering can take seconds: run it as a cancellable task.
                let key = id.to_string();
                let this = self.clone();
                let id2 = id.clone();
                let key2 = key.clone();
                // Hold the lock across spawn so the task cannot finish before registration.
                let mut inflight = self.inflight.lock().unwrap();
                let handle = tokio::spawn(async move {
                    let r = this.render(&params).await;
                    if this.inflight.lock().unwrap().remove(&key2).is_some() {
                        this.respond(&id2, r);
                    }
                });
                inflight.insert(key, handle.abort_handle());
            }
            (m, Some(id)) => {
                let r = self.handle_request(m, &params);
                self.respond(&id, r);
            }
        }
        None
    }

    fn check_ready(&self) -> Result<(), (i64, String)> {
        let st = self.state.lock().unwrap();
        if st.shutdown {
            return Err(rpc_err(INVALID_REQUEST, "server is shut down"));
        }
        if !st.ready {
            return Err(rpc_err(SERVER_NOT_INITIALIZED, "preview/initialize + preview/initialized required first"));
        }
        Ok(())
    }

    fn handle_request(&self, method: &str, params: &Value) -> RpcResult {
        match method {
            "preview/initialize" => self.initialize(params),
            "preview/shutdown" => {
                let mut st = self.state.lock().unwrap();
                if !st.initialize_seen {
                    return Err(rpc_err(SERVER_NOT_INITIALIZED, "not initialized"));
                }
                st.shutdown = true;
                Ok(Value::Null)
            }
            "preview/targets" => {
                self.check_ready()?;
                Ok(self.targets(params))
            }
            "preview/targetsForDocument" => {
                self.check_ready()?;
                let uri = params
                    .get("uri")
                    .and_then(Value::as_str)
                    .ok_or_else(|| rpc_err(INVALID_PARAMS, "uri required"))?;
                let mut st = self.state.lock().unwrap();
                let id = target_id_for(uri);
                if !st.targets.contains_key(&id) {
                    let ok = file_uri_to_path(uri).map(|p| is_markdown(&p)).unwrap_or(false);
                    if !ok {
                        return Ok(json!({"targets": []}));
                    }
                    st.targets.insert(
                        id.clone(),
                        Target { id: id.clone(), uri: uri.into(), text: None, revision: 0, viewport: Viewport::default() },
                    );
                }
                Ok(json!({"targets": [st.targets[&id].descriptor()]}))
            }
            other => {
                // Unknown methods still require a live session.
                if !self.state.lock().unwrap().initialize_seen {
                    return Err(rpc_err(SERVER_NOT_INITIALIZED, "not initialized"));
                }
                Err(rpc_err(METHOD_NOT_FOUND, format!("method not found: {other}")))
            }
        }
    }

    fn initialize(&self, p: &Value) -> RpcResult {
        let mut st = self.state.lock().unwrap();
        if st.initialize_seen {
            return Err(rpc_err(INVALID_REQUEST, "already initialized"));
        }
        if let Some(v) = p.get("pspVersion").and_then(Value::as_str) {
            // Pre-1.0: the minor version must match.
            let minor = |s: &str| s.split('.').take(2).collect::<Vec<_>>().join(".");
            if minor(v) != minor(PSP_VERSION) {
                return Err(rpc_err(INVALID_PARAMS, format!("unsupported pspVersion {v}; server speaks {PSP_VERSION}")));
            }
        }
        let cc = p.get("clientCapabilities").cloned().unwrap_or(Value::Null);
        st.caps = ClientCaps {
            formats: str_list(cc.get("formats")),
            transports: str_list(cc.get("transports")),
            allow_scripts: cc.pointer("/html/allowScripts").and_then(Value::as_bool).unwrap_or(false),
            max_inline: cc.get("maxInlineBytes").and_then(Value::as_u64).unwrap_or(DEFAULT_MAX_INLINE),
        };
        st.root = p.get("rootUri").and_then(Value::as_str).map(String::from);
        st.root_dir = st.root.as_deref().and_then(file_uri_to_path);
        st.initialize_seen = true;
        Ok(json!({
            "pspVersion": PSP_VERSION,
            "serverInfo": {"name": "mdpsp", "version": env!("CARGO_PKG_VERSION")},
            "capabilities": {
                "formats": ["html", "png"],
                "transports": ["inline-html", "inline-base64", "file-uri"],
                "html": {
                    "allowScripts": st.caps.allow_scripts,
                    "allowExternalUrls": false,
                    "supportsStyleSheets": true,
                    "supportsFragments": false,
                    "supportsPatches": false
                },
                "supportsIncrementalRegions": false,
                "supportsHitTesting": false,
                "debounceMs": 50
            }
        }))
    }

    fn targets(&self, params: &Value) -> Value {
        let st = self.state.lock().unwrap();
        let mut list: Vec<Value> = st.targets.values().map(Target::descriptor).collect();
        let root = params
            .get("rootUri")
            .and_then(Value::as_str)
            .and_then(file_uri_to_path)
            .or_else(|| st.root_dir.clone());
        if let Some(root) = root {
            let mut found = Vec::new();
            scan_markdown(&root, 0, &mut found);
            for p in found {
                if let Ok(u) = url::Url::from_file_path(&p) {
                    let uri = u.to_string();
                    let id = target_id_for(&uri);
                    if !st.targets.contains_key(&id) {
                        let t = Target { id, uri, text: None, revision: 0, viewport: Viewport::default() };
                        list.push(t.descriptor());
                    }
                }
            }
        }
        json!({"targets": list})
    }

    fn did_change(&self, p: &Value) -> Result<(), (i64, String)> {
        self.check_ready()?;
        let uri = p.get("uri").and_then(Value::as_str);
        let id = p
            .get("targetId")
            .and_then(Value::as_str)
            .map(String::from)
            .or_else(|| uri.map(target_id_for))
            .ok_or_else(|| rpc_err(INVALID_PARAMS, "targetId or uri required"))?;
        let revision = p.get("revision").and_then(Value::as_u64).ok_or_else(|| rpc_err(INVALID_PARAMS, "revision required"))?;

        let snapshot = {
            let mut st = self.state.lock().unwrap();
            let t = match st.targets.get_mut(&id) {
                Some(t) => t,
                None => {
                    let uri = uri.ok_or_else(|| rpc_err(INVALID_PARAMS, "unknown target and no uri"))?;
                    st.targets.entry(id.clone()).or_insert(Target {
                        id: id.clone(),
                        uri: uri.into(),
                        text: None,
                        revision: 0,
                        viewport: Viewport::default(),
                    })
                }
            };
            if t.revision > revision || (t.revision == revision && t.revision != 0) {
                return Err(rpc_err(CONTENT_MODIFIED, format!("stale revision {revision} < {}", t.revision)));
            }
            t.revision = revision;
            if let Some(text) = p.get("text").and_then(Value::as_str) {
                t.text = Some(text.to_string());
            }
            if let Some(v) = p.get("viewport") {
                t.viewport.merge(v);
            }
            t.clone()
        };
        // Markdown has no parse errors; diagnostics are published (empty) so clients can clear old ones.
        self.diagnostics(&snapshot, revision, vec![]);
        Ok(())
    }

    async fn render(&self, p: &Value) -> RpcResult {
        self.check_ready()?;
        let started = Instant::now();
        let id = p.get("targetId").and_then(Value::as_str).ok_or_else(|| rpc_err(INVALID_PARAMS, "targetId required"))?;
        let revision = p.get("revision").and_then(Value::as_u64).ok_or_else(|| rpc_err(INVALID_PARAMS, "revision required"))?;

        let (mut target, caps) = {
            let mut st = self.state.lock().unwrap();
            let caps = (st.caps.formats.clone(), st.caps.transports.clone(), st.caps.allow_scripts, st.caps.max_inline);
            let t = st.targets.get_mut(id).ok_or_else(|| rpc_err(INVALID_PARAMS, format!("unknown target {id}")))?;
            if revision < t.revision {
                return Err(rpc_err(CONTENT_MODIFIED, format!("stale render: revision {revision} < {}", t.revision)));
            }
            t.revision = revision;
            if let Some(v) = p.get("viewport") {
                t.viewport.merge(v);
            }
            (t.clone(), caps)
        };
        let (client_formats, client_transports, allow_scripts, max_inline) = caps;

        // Negotiate format: preferred if both sides support it, else html.
        let supported = ["html", "png"];
        let allowed = |f: &str| supported.contains(&f) && (client_formats.is_empty() || client_formats.iter().any(|x| x == f));
        let preferred = p.get("preferredFormat").and_then(Value::as_str).unwrap_or("html");
        let format = if allowed(preferred) {
            preferred
        } else if allowed("html") {
            "html"
        } else if allowed("png") {
            "png"
        } else {
            return Err(rpc_err(INVALID_PARAMS, "no mutually supported format"));
        };
        if format != preferred {
            self.log(2, format!("format '{preferred}' unsupported; falling back to '{format}'"));
        }

        // Negotiate transport.
        let mut req_transports = str_list(p.get("allowedTransports"));
        if req_transports.is_empty() {
            req_transports = client_transports.clone();
        }
        let inline_name = if format == "png" { "inline-base64" } else { "inline-html" };
        let ok = |t: &str| {
            (req_transports.is_empty() || req_transports.iter().any(|x| x == t))
                && (client_transports.is_empty() || client_transports.iter().any(|x| x == t))
        };

        // Source text.
        let text = match target.text.clone() {
            Some(t) => t,
            None => {
                let path = file_uri_to_path(&target.uri).ok_or_else(|| rpc_err(INVALID_PARAMS, "target has no text and sourceUri is not a file: URI"))?;
                tokio::fs::read_to_string(&path)
                    .await
                    .map_err(|e| rpc_err(INTERNAL_ERROR, format!("reading {}: {e}", path.display())))?
            }
        };
        let theme = match target.viewport.theme.as_str() {
            "dark" | "high-contrast" => Theme::Dark,
            _ => Theme::Light,
        };
        let vp = target.viewport.clone();
        target.text = None;
        let internal = |e: RenderError| rpc_err(INTERNAL_ERROR, e.to_string());

        let mut result = json!({"targetId": id, "revision": revision, "format": format});
        let (bytes, width, height): (Vec<u8>, u32, u32);
        let mime;
        let ext;
        if format == "png" {
            let html = renderer::markdown_to_html(&text, &HtmlOptions { theme, offline: true, scripts: true });
            let browser = self.engine.browser().await.map_err(internal)?;
            let png = browser.render(&html, vp.width, vp.scale).await.map_err(internal)?;
            let (w, h) = png_dimensions(&png).unwrap_or((vp.width, vp.height));
            (bytes, width, height) = (png, w, h);
            mime = "image/png";
            ext = "png";
        } else {
            let html = if allow_scripts {
                renderer::markdown_to_html(&text, &HtmlOptions { theme, offline: true, scripts: true })
            } else {
                // Client forbids scripts: pre-render math/diagrams in the browser and strip scripts.
                let full = renderer::markdown_to_html(&text, &HtmlOptions { theme: theme.clone(), offline: true, scripts: true });
                match self.engine.browser().await {
                    Ok(b) => b.render_static_html(&full, vp.width).await.map_err(internal)?,
                    Err(e) => {
                        self.log(2, format!("no browser for static pre-render ({e}); math/Mermaid will be unrendered"));
                        self.diagnostics(
                            &target,
                            revision,
                            vec![json!({
                                "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 0}},
                                "severity": 2, "code": "W001", "source": "mdpsp",
                                "message": "No headless browser available: math and Mermaid are not pre-rendered"
                            })],
                        );
                        renderer::markdown_to_html(&text, &HtmlOptions { theme, offline: true, scripts: false })
                    }
                }
            };
            (bytes, width, height) = (html.into_bytes(), vp.width, vp.height);
            mime = "text/html";
            ext = "html";
        }

        let use_file = if bytes.len() as u64 > max_inline && ok("file-uri") {
            true
        } else if ok(inline_name) {
            false
        } else if ok("file-uri") {
            true
        } else {
            return Err(rpc_err(INVALID_PARAMS, format!("no mutually supported transport for {format}")));
        };

        let payload = if use_file {
            let uri = write_atomic(&target.id, revision, ext, &bytes).await.map_err(|e| rpc_err(INTERNAL_ERROR, e.to_string()))?;
            if format == "png" {
                json!({"transport": "file-uri", "mimeType": mime, "uri": uri})
            } else {
                json!({"transport": "file-uri", "mode": "full", "mimeType": mime, "charset": "utf-8", "uri": uri})
            }
        } else if format == "png" {
            json!({"transport": "inline-base64", "mimeType": mime, "data": base64::engine::general_purpose::STANDARD.encode(&bytes)})
        } else {
            json!({"transport": "inline-html", "mode": "full", "mimeType": mime, "charset": "utf-8",
                   "content": String::from_utf8_lossy(&bytes)})
        };
        result[if format == "html" { "html" } else { "image" }] = payload;
        result["width"] = json!(width);
        result["height"] = json!(height);
        result["renderTimeMs"] = json!(started.elapsed().as_millis() as u64);

        // Drop results that became stale while rendering.
        let current = self.state.lock().unwrap().targets.get(id).map(|t| t.revision).unwrap_or(revision);
        if current > revision {
            return Err(rpc_err(CONTENT_MODIFIED, format!("revision {revision} superseded by {current}")));
        }
        self.log(3, format!("Rendered revision {revision} ({format}) in {}ms", started.elapsed().as_millis()));
        Ok(result)
    }
}

fn scan_markdown(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 4 || out.len() >= 200 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "node_modules" || name == "target" {
            continue;
        }
        match e.file_type() {
            Ok(t) if t.is_dir() => scan_markdown(&p, depth + 1, out),
            Ok(t) if t.is_file() && is_markdown(&p) => out.push(p),
            _ => {}
        }
    }
}

fn png_dimensions(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() < 24 || &b[1..4] != b"PNG" {
        return None;
    }
    Some((u32::from_be_bytes(b[16..20].try_into().ok()?), u32::from_be_bytes(b[20..24].try_into().ok()?)))
}

/// Write to a temp file then atomically rename into a revision-scoped path.
async fn write_atomic(target_id: &str, revision: u64, ext: &str, bytes: &[u8]) -> std::io::Result<String> {
    let dir = std::env::temp_dir().join(format!("mdpsp-{}", std::process::id()));
    tokio::fs::create_dir_all(&dir).await?;
    let stem: String = target_id.chars().filter(|c| c.is_ascii_alphanumeric()).rev().take(32).collect::<Vec<_>>().into_iter().rev().collect();
    let final_path = dir.join(format!("{stem}-r{revision}.{ext}"));
    let tmp = dir.join(format!(".{stem}-r{revision}.{ext}.tmp"));
    tokio::fs::write(&tmp, bytes).await?;
    tokio::fs::rename(&tmp, &final_path).await?;
    url::Url::from_file_path(&final_path)
        .map(|u| u.to_string())
        .map_err(|_| std::io::Error::other("cannot build file URI"))
}

// ---------------------------------------------------------------- serving

/// Serve one PSP connection. Returns the exit code requested by `preview/exit`
/// (0 after shutdown, 1 otherwise; also 1 on EOF without exit).
pub async fn serve<R, W>(reader: R, mut writer: W, engine: Arc<Engine>) -> i32
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let (tx, mut rx) = mpsc::unbounded_channel::<Value>();
    let session = Arc::new(Session {
        engine,
        state: Mutex::new(State::default()),
        inflight: Mutex::new(HashMap::new()),
        out: tx,
    });
    let writer_task = tokio::spawn(async move {
        while let Some(m) = rx.recv().await {
            if write_message(&mut writer, &m).await.is_err() {
                break;
            }
        }
    });

    let mut reader = BufReader::new(reader);
    let code = loop {
        match read_message(&mut reader).await {
            Ok(Some(body)) => match serde_json::from_slice::<Value>(&body) {
                Ok(Value::Array(_)) => session.send(json!({"jsonrpc":"2.0","id":null,"error":{"code":INVALID_REQUEST,"message":"batches unsupported"}})),
                Ok(v) => {
                    if let Some(code) = session.dispatch(v) {
                        break code;
                    }
                }
                Err(e) => session.send(json!({"jsonrpc":"2.0","id":null,"error":{"code":PARSE_ERROR,"message":e.to_string()}})),
            },
            Ok(None) => break 1,
            Err(e) => {
                tracing::warn!("framing error: {e}");
                break 1;
            }
        }
    };
    for (_, h) in session.inflight.lock().unwrap().drain() {
        h.abort();
    }
    drop(session); // closes the channel once in-flight tasks are gone
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), writer_task).await;
    code
}

/// stdio transport. Returns the process exit code.
pub async fn serve_stdio(engine: Arc<Engine>) -> i32 {
    tracing::info!("PSP server on stdio");
    tokio::select! {
        c = serve(tokio::io::stdin(), tokio::io::stdout(), engine) => c,
        _ = tokio::signal::ctrl_c() => { tracing::info!("interrupted; shutting down"); 0 }
    }
}

/// TCP transport; each connection is an independent session sharing one browser.
pub async fn serve_tcp(addr: &str, engine: Arc<Engine>) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("PSP server listening on {}", listener.local_addr()?);
    let mut conns = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            r = listener.accept() => {
                let (sock, peer) = r?;
                tracing::info!("connection from {peer}");
                let engine = engine.clone();
                conns.spawn(async move {
                    let (r, w) = sock.into_split();
                    let code = serve(r, w, engine).await;
                    tracing::info!("connection {peer} closed (exit={code})");
                });
            }
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("interrupted; shutting down");
                break;
            }
        }
    }
    conns.abort_all();
    while conns.join_next().await.is_some() {}
    Ok(())
}

#[cfg(test)]
mod tests;
