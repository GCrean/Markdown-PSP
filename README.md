# mdpsp

A cross-platform command-line tool that renders Markdown to standalone **HTML** and high-resolution **PNG**, with built-in support for GitHub Flavored Markdown, syntax highlighting, LaTeX math (KaTeX) and Mermaid diagrams. It can also run as a long-lived server speaking the **Preview Server Protocol (PSP) v0.1.0**, so editors and IDEs can request live previews.

## Features

- **GFM**: tables, task lists, footnotes, strikethrough, autolinks (via [comrak](https://github.com/kivikakk/comrak)).
- **Syntax highlighting** for fenced code blocks (via [syntect](https://github.com/trishume/syntect)).
- **Math**: inline `$...$` and block `$$...$$` rendered with KaTeX.
- **Mermaid**: ` ```mermaid ` blocks rendered as SVG diagrams.
- **Self-contained HTML**: KaTeX (with fonts) and Mermaid are embedded, so output works offline. Use `--cdn` for smaller files.
- **Full-page PNG** capture through headless Chrome/Chromium/Edge, waiting for fonts, math and diagrams before taking the screenshot.
- **Themes**: `light`, `dark`, or your own CSS file.
- **PSP server mode** over stdio or TCP, with a shared browser instance, revision tracking and request cancellation.

## Installation

### Prerequisites

- [Rust](https://rustup.rs) 1.75 or newer (stable).
- For PNG output (and PSP clients that disallow scripts): Google Chrome, Chromium or Microsoft Edge. The browser is auto-detected. Otherwise set the `CHROME` environment variable or pass `--chrome <PATH>`.

### Build from source

```sh
git clone <this-repository-url>
cd Markdown-PSP
cargo build --release
```

The binary is written to `target/release/mdpsp` (`mdpsp.exe` on Windows). To install it onto your `PATH`:

```sh
cargo install --path .
```

Supported on Windows, macOS and Linux (x86_64 and aarch64).

## Usage

### Render a file

```sh
# HTML
mdpsp -i README.md -o readme.html

# PNG (format inferred from the extension)
mdpsp -i README.md -o readme.png

# Dark theme, narrower page, 3x pixel density
mdpsp -i doc.md -o doc.png --theme dark --width 900 --scale 3

# From stdin to stdout
cat doc.md | mdpsp > doc.html
```

### Options

| Option | Description | Default |
|---|---|---|
| `-i, --input <PATH>` | Input Markdown file. `-` or omitted reads stdin. | stdin |
| `-o, --output <PATH>` | Output `.html` or `.png`. HTML goes to stdout if omitted. | |
| `-f, --format <html\|png>` | Override the format inferred from `--output`. | inferred |
| `--theme <THEME>` | `light`, `dark`, or a path to a custom CSS file. | `light` |
| `--width <PX>` | Viewport width for PNG output. | `1200` |
| `--scale <FLOAT>` | Device scale factor for PNG output. | `2.0` |
| `--offline` / `--cdn` | Embed KaTeX/Mermaid (default) or load them from a CDN. HTML output only. | `--offline` |
| `--chrome <PATH>` | Path to a Chrome/Chromium/Edge executable. | auto-detect |
| `--psp` | Run as a PSP server. | |
| `--port <PORT>`, `--bind <ADDR>` | Serve PSP over TCP instead of stdio. | `7878`, `127.0.0.1` |

Logging goes to stderr and is controlled with `RUST_LOG` (for example `RUST_LOG=debug`).

### Examples

The [`examples/`](examples) folder contains sample Markdown files covering basics, GFM, math, Mermaid, code highlighting and a combined kitchen-sink document. Rendered HTML and PNG output for each is in [`examples-result/`](examples-result).

## PSP server mode

```sh
mdpsp --psp                      # stdio (default PSP transport)
mdpsp --psp --port 7878          # TCP on 127.0.0.1:7878
mdpsp --psp --bind 127.0.0.1 --port 9000
```

The server implements [PSP v0.1.0](protocols/preview_server_protocol_psp_v0_1_0.md): JSON-RPC 2.0 with `Content-Length` framing.

- **Lifecycle**: `preview/initialize` → `preview/initialized`, then `preview/shutdown` + `preview/exit`.
- **Targets**: `preview/targets`, `preview/targetsForDocument` (Markdown files are discovered under `rootUri`).
- **Changes and rendering**: `preview/didChange` (full text, monotonic `revision`) and `preview/render`.
- **Formats**: `html` and `png`. Other requested formats fall back to `html`.
- **Transports**: `inline-html`, `inline-base64` and `file-uri` (written atomically to a temp file).
- **Notifications**: `preview/publishDiagnostics` and `preview/logMessage`.
- **Cancellation**: `$/cancelRequest`. Stale revisions are rejected with error `-32801`.
- **Stdio**: stdout carries only framed messages. All logs go to stderr.
- **Errors**: the spec defines no error codes, so standard JSON-RPC/LSP codes are used (`-32700`, `-32600`, `-32601`, `-32602`, `-32603`, `-32002`, `-32800`, `-32801`).

If a client declares `allowScripts: false`, the server pre-renders math and Mermaid in the headless browser and returns script-free HTML.

A minimal session (shown unframed for readability):

```jsonc
→ {"jsonrpc":"2.0","id":1,"method":"preview/initialize","params":{"pspVersion":"0.1.0","clientCapabilities":{"formats":["html","png"]}}}
← {"jsonrpc":"2.0","id":1,"result":{"pspVersion":"0.1.0","serverInfo":{"name":"mdpsp",...},"capabilities":{...}}}
→ {"jsonrpc":"2.0","method":"preview/initialized","params":{}}
→ {"jsonrpc":"2.0","method":"preview/didChange","params":{"targetId":"psp://target/doc","uri":"file:///w/a.md","revision":1,"text":"# Hello $x^2$"}}
→ {"jsonrpc":"2.0","id":2,"method":"preview/render","params":{"targetId":"psp://target/doc","revision":1,"preferredFormat":"png"}}
← {"jsonrpc":"2.0","id":2,"result":{"format":"png","width":800,"height":...,"image":{"transport":"inline-base64","mimeType":"image/png","data":"..."}}}
```

## Development

```sh
cargo test            # unit tests + integration tests (PNG test needs a browser; it is skipped if none is found)
cargo build --release
```

Project layout:

```
src/main.rs            entrypoint and CLI dispatch
src/cli.rs             clap definitions
src/renderer/mod.rs    Markdown -> HTML pipeline, highlighting, embedded assets
src/renderer/png.rs    headless browser lifecycle and PNG capture
src/psp/mod.rs         PSP framing, session state machine, server
assets/                embedded KaTeX, Mermaid and base CSS
protocols/             PSP specification
```

## License

No license has been chosen yet. Add a `LICENSE` file before publishing. Bundled third-party assets are KaTeX (MIT) and Mermaid (MIT).
