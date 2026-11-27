use super::*;
use tokio::io::{duplex, DuplexStream};

struct Client {
    r: BufReader<DuplexStream>,
    w: DuplexStream,
}

impl Client {
    async fn send(&mut self, v: Value) {
        write_message(&mut self.w, &v).await.unwrap();
    }
    async fn recv(&mut self) -> Value {
        let body = read_message(&mut self.r).await.unwrap().expect("eof");
        serde_json::from_slice(&body).unwrap()
    }
    /// Receive until the response with this id, skipping notifications.
    async fn response(&mut self, id: i64) -> Value {
        loop {
            let m = self.recv().await;
            if m.get("id") == Some(&json!(id)) {
                return m;
            }
        }
    }
}

fn start() -> (Client, tokio::task::JoinHandle<i32>) {
    let (c_w, s_r) = duplex(1 << 20);
    let (s_w, c_r) = duplex(1 << 20);
    let engine = Arc::new(Engine::new(None));
    let h = tokio::spawn(serve(s_r, s_w, engine));
    (Client { r: BufReader::new(c_r), w: c_w }, h)
}

async fn handshake(c: &mut Client, allow_scripts: bool) -> Value {
    c.send(json!({"jsonrpc":"2.0","id":1,"method":"preview/initialize","params":{
        "pspVersion":"0.1.0","rootUri":"file:///nonexistent",
        "clientCapabilities":{"formats":["html","png"],"transports":["inline-html","inline-base64","file-uri"],
        "html":{"allowScripts":allow_scripts}}}})).await;
    let r = c.response(1).await;
    c.send(json!({"jsonrpc":"2.0","method":"preview/initialized","params":{}})).await;
    r
}

#[tokio::test]
async fn framing_roundtrip_and_errors() {
    let (mut a, b) = duplex(4096);
    let msg = json!({"jsonrpc":"2.0","id":1,"method":"x","params":{"s":"héllo"}});
    write_message(&mut a, &msg).await.unwrap();
    let mut r = BufReader::new(b);
    let body = read_message(&mut r).await.unwrap().unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), msg);

    // Extra headers and case-insensitive names are accepted.
    let raw = b"content-type: x\r\nCONTENT-LENGTH: 2\r\n\r\n{}";
    let mut r = BufReader::new(&raw[..]);
    assert_eq!(read_message(&mut r).await.unwrap().unwrap(), b"{}");
    // Missing length is an error; clean EOF is None.
    let mut r = BufReader::new(&b"X: y\r\n\r\n"[..]);
    assert!(read_message(&mut r).await.is_err());
    let mut r = BufReader::new(&b""[..]);
    assert!(read_message(&mut r).await.unwrap().is_none());
}

#[tokio::test]
async fn render_before_initialize_is_rejected() {
    let (mut c, _h) = start();
    c.send(json!({"jsonrpc":"2.0","id":5,"method":"preview/render","params":{"targetId":"t","revision":1}})).await;
    let r = c.response(5).await;
    assert_eq!(r["error"]["code"], SERVER_NOT_INITIALIZED);
}

#[tokio::test]
async fn handshake_render_html_and_shutdown() {
    let (mut c, h) = start();
    let init = handshake(&mut c, true).await;
    assert_eq!(init["result"]["pspVersion"], "0.1.0");
    assert_eq!(init["result"]["capabilities"]["formats"], json!(["html", "png"]));

    c.send(json!({"jsonrpc":"2.0","method":"preview/didChange","params":{
        "targetId":"psp://target/doc-1","uri":"file:///w/a.md","revision":1,
        "text":"# Title\n\n$x^2$\n\n```mermaid\ngraph TD; A-->B;\n```\n"}})).await;
    c.send(json!({"jsonrpc":"2.0","id":2,"method":"preview/render","params":{
        "targetId":"psp://target/doc-1","revision":1,"preferredFormat":"html",
        "allowedTransports":["inline-html"]}})).await;
    let r = c.response(2).await;
    let res = &r["result"];
    assert_eq!(res["format"], "html");
    assert_eq!(res["revision"], 1);
    assert_eq!(res["html"]["transport"], "inline-html");
    let content = res["html"]["content"].as_str().unwrap();
    assert!(content.contains("<h1>") && content.contains("class=\"mermaid\"") && content.contains("data-math-style"));

    c.send(json!({"jsonrpc":"2.0","id":99,"method":"preview/shutdown","params":null})).await;
    assert_eq!(c.response(99).await["result"], Value::Null);
    c.send(json!({"jsonrpc":"2.0","method":"preview/exit"})).await;
    assert_eq!(h.await.unwrap(), 0);
}

#[tokio::test]
async fn exit_without_shutdown_is_nonzero() {
    let (mut c, h) = start();
    handshake(&mut c, true).await;
    c.send(json!({"jsonrpc":"2.0","method":"preview/exit"})).await;
    assert_eq!(h.await.unwrap(), 1);
}

#[tokio::test]
async fn stale_revisions_are_dropped() {
    let (mut c, _h) = start();
    handshake(&mut c, true).await;
    c.send(json!({"jsonrpc":"2.0","method":"preview/didChange","params":{
        "targetId":"t","uri":"file:///w/a.md","revision":5,"text":"new"}})).await;
    c.send(json!({"jsonrpc":"2.0","id":3,"method":"preview/render","params":{"targetId":"t","revision":4}})).await;
    assert_eq!(c.response(3).await["error"]["code"], CONTENT_MODIFIED);
}

#[tokio::test]
async fn unsupported_format_falls_back_to_html_and_file_uri_works() {
    let (mut c, _h) = start();
    handshake(&mut c, true).await;
    c.send(json!({"jsonrpc":"2.0","method":"preview/didChange","params":{
        "targetId":"t","uri":"file:///w/a.md","revision":1,"text":"hi"}})).await;
    c.send(json!({"jsonrpc":"2.0","id":4,"method":"preview/render","params":{
        "targetId":"t","revision":1,"preferredFormat":"rgba","allowedTransports":["file-uri"]}})).await;
    let r = c.response(4).await;
    assert_eq!(r["result"]["format"], "html");
    let uri = r["result"]["html"]["uri"].as_str().unwrap();
    let path = file_uri_to_path(uri).unwrap();
    assert!(std::fs::read_to_string(path).unwrap().contains("<p>hi</p>"));
}

#[tokio::test]
async fn unknown_method_and_bad_json() {
    let (mut c, _h) = start();
    handshake(&mut c, true).await;
    c.send(json!({"jsonrpc":"2.0","id":7,"method":"preview/nope","params":{}})).await;
    assert_eq!(c.response(7).await["error"]["code"], METHOD_NOT_FOUND);
    // Raw invalid JSON in a valid frame.
    c.w.write_all(b"Content-Length: 3\r\n\r\n{x}").await.unwrap();
    let m = c.recv().await;
    assert_eq!(m["error"]["code"], PARSE_ERROR);
}
