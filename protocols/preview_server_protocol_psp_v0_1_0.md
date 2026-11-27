\# Preview Server Protocol (PSP) Specification v0.1.0 (LLM Reference)



\## 1. Purpose \& Design Goals

The \*\*Preview Server Protocol (PSP)\*\* is a JSON-RPC 2.0 protocol modeled on the Language Server Protocol (LSP) and Build Server Protocol (BSP). It standardizes communication between an IDE/editor client and a preview renderer server so visual previews (`png`, `svg`, `rgba`, `html`) can be rendered incrementally and decoupled from editor UI code.



Key invariants for any PSP client or server implementation:

\- \*\*Monotonic Revisions:\*\* Every document/target state change and render request uses a non-negative integer `revision` (or `version`). Servers must ignore or drop stale renders when a newer `revision` arrives, and clients must never overwrite newer frames with older responses.

\- \*\*Cancellation:\*\* Clients may cancel in-flight work using JSON-RPC 2.0 notification `$/cancelRequest` with `{"id": <request-id>}`.

\- \*\*Clean Stdio Channel:\*\* When using `stdio` transport, `stdout` carries ONLY framed JSON-RPC messages. All human/debug logs go to `stderr` or `preview/logMessage`.

\- \*\*Atomic File Outputs:\*\* When using `file-uri` transport, servers must write to a temporary file and atomically rename (or use revision-scoped paths) before returning the URI so clients never read partial files.



\---



\## 2. Wire Framing \& Transport

\- \*\*Framing:\*\* LSP/BSP-style header block followed by a UTF-8 JSON-RPC 2.0 payload:

&#x20; ```http

&#x20; Content-Length: <byte-length>\\r\\n

&#x20; \\r\\n

&#x20; <json-rpc-2.0-object>

&#x20; ```

\- \*\*Transports:\*\* `stdio` (default child process), Unix domain socket / Windows named pipe, or TCP loopback.

\- \*\*Workspace Discovery (Optional):\*\* `<workspace>/.psp/<renderer>.json` may declare:

&#x20; ```json

&#x20; {

&#x20;   "name": "example-preview-server",

&#x20;   "version": "0.1.0",

&#x20;   "pspVersion": "0.1.0",

&#x20;   "formats": \["html", "svg", "png", "rgba"],

&#x20;   "argv": \["example-preview-server", "--stdio"]

&#x20; }

&#x20; ```



\---



\## 3. Core Types



\### `Format`

`"png" | "svg" | "rgba" | "html"`



\### `Transport`

`"inline-base64" | "inline-svg" | "inline-html" | "file-uri" | "shared-memory"`



\### `Rect`

```json

{ "x": 0, "y": 0, "width": 100, "height": 50 }

```



\### `Viewport`

```json

{

&#x20; "width": 800,

&#x20; "height": 1200,

&#x20; "dpi": 203,

&#x20; "scale": 1.0,

&#x20; "theme": "light"

}

```

\- `theme` (optional): `"light" | "dark" | "high-contrast"`



\### `PreviewTarget`

```json

{

&#x20; "id": "psp://target/doc-1",

&#x20; "displayName": "Main Preview",

&#x20; "sourceUri": "file:///workspace/src/main.dsl",

&#x20; "relatedUris": \["file:///workspace/assets/logo.png"],

&#x20; "supportedFormats": \["html", "svg", "png", "rgba"],

&#x20; "viewport": { "width": 800, "height": 600, "scale": 1.0 }

}

```



\### `Position`, `Range`, `Diagnostic` (LSP-Compatible)

\- `Position`: `{"line": <0-based int>, "character": <0-based int>}`

\- `Range`: `{"start": Position, "end": Position}`

\- `Diagnostic`:

&#x20; ```json

&#x20; {

&#x20;   "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 5 } },

&#x20;   "severity": 1,

&#x20;   "code": "E001",

&#x20;   "source": "psp-renderer",

&#x20;   "message": "Invalid dimension"

&#x20; }

&#x20; ```

&#x20; - `severity`: `1` = Error, `2` = Warning, `3` = Information, `4` = Hint.



\---



\## 4. Lifecycle Methods



\### `preview/initialize` (Client -> Server Request)

Exchanges version and static capabilities. Must be the first request sent.

```json

{

&#x20; "jsonrpc": "2.0",

&#x20; "id": 1,

&#x20; "method": "preview/initialize",

&#x20; "params": {

&#x20;   "processId": 1234,

&#x20;   "pspVersion": "0.1.0",

&#x20;   "rootUri": "file:///workspace",

&#x20;   "clientCapabilities": {

&#x20;     "formats": \["html", "svg", "png", "rgba"],

&#x20;     "transports": \["inline-html", "inline-svg", "inline-base64", "file-uri", "shared-memory"],

&#x20;     "html": {

&#x20;       "allowScripts": false,

&#x20;       "allowExternalUrls": false,

&#x20;       "supportsStyleSheets": true,

&#x20;       "supportsFragments": true,

&#x20;       "supportsPatches": false

&#x20;     },

&#x20;     "supportsIncrementalRegions": true,

&#x20;     "supportsHitTesting": false,

&#x20;     "maxInlineBytes": 262144

&#x20;   }

&#x20; }

}

```



\### `preview/initialize` (Server -> Client Response)

```json

{

&#x20; "jsonrpc": "2.0",

&#x20; "id": 1,

&#x20; "result": {

&#x20;   "pspVersion": "0.1.0",

&#x20;   "serverInfo": { "name": "example-preview-server", "version": "0.1.0" },

&#x20;   "capabilities": {

&#x20;     "formats": \["html", "png"],

&#x20;     "transports": \["inline-html", "inline-base64", "file-uri"],

&#x20;     "html": {

&#x20;       "allowScripts": false,

&#x20;       "allowExternalUrls": false,

&#x20;       "supportsStyleSheets": true,

&#x20;       "supportsFragments": true,

&#x20;       "supportsPatches": false

&#x20;     },

&#x20;     "supportsIncrementalRegions": true,

&#x20;     "supportsHitTesting": false,

&#x20;     "debounceMs": 50

&#x20;   }

&#x20; }

}

```



\### `preview/initialized` (Client -> Server Notification)

Sent after receiving `preview/initialize` response:

```json

{ "jsonrpc": "2.0", "method": "preview/initialized", "params": {} }

```



\### `preview/shutdown` (Client -> Server Request) \& `preview/exit` (Client -> Server Notification)

\- `preview/shutdown`: Request `{"jsonrpc": "2.0", "id": 99, "method": "preview/shutdown", "params": null}` -> Result `null`.

\- `preview/exit`: Notification `{"jsonrpc": "2.0", "method": "preview/exit"}` -> Server exits process (code `0` if shutdown was requested, non-zero otherwise).



\---



\## 5. Target Discovery, Change Tracking \& Rendering



\### `preview/targets` (Client -> Server Request)

Returns available `PreviewTarget` items for the workspace.

\- Params: `{"rootUri": "file:///workspace"}` (optional)

\- Result: `{"targets": \[PreviewTarget, ...]}`



\### `preview/targetsForDocument` (Client -> Server Request)

Maps a document URI to matching `PreviewTarget`s.

\- Params: `{"uri": "file:///workspace/src/main.dsl"}`

\- Result: `{"targets": \[PreviewTarget, ...]}`



\### `preview/didChange` (Client -> Server Notification)

Notifies the server of source text, asset, or viewport updates.

```json

{

&#x20; "jsonrpc": "2.0",

&#x20; "method": "preview/didChange",

&#x20; "params": {

&#x20;   "targetId": "psp://target/doc-1",

&#x20;   "uri": "file:///workspace/src/main.dsl",

&#x20;   "revision": 10,

&#x20;   "text": "<updated full text or omit if asset/viewport-only>",

&#x20;   "changedUris": \["file:///workspace/assets/logo.png"],

&#x20;   "viewport": { "width": 800, "height": 600, "scale": 1.0 },

&#x20;   "dirtyRects": \[{ "x": 0, "y": 0, "width": 200, "height": 100 }]

&#x20; }

}

```



\### `preview/render` (Client -> Server Request)

Requests a rendered preview frame for `targetId` at `revision`.

```json

{

&#x20; "jsonrpc": "2.0",

&#x20; "id": 2,

&#x20; "method": "preview/render",

&#x20; "params": {

&#x20;   "targetId": "psp://target/doc-1",

&#x20;   "revision": 10,

&#x20;   "preferredFormat": "html",

&#x20;   "allowedTransports": \["inline-html", "file-uri"],

&#x20;   "viewport": { "width": 800, "height": 600, "scale": 1.0 },

&#x20;   "dirtyRects": \[{ "x": 0, "y": 0, "width": 200, "height": 100 }]

&#x20; }

}

```



\---



\## 6. Format \& Transport Payloads (`preview/render` Result)



A `preview/render` result object has this base shape:

```json

{

&#x20; "targetId": "psp://target/doc-1",

&#x20; "revision": 10,

&#x20; "format": "html",

&#x20; "width": 800,

&#x20; "height": 600,

&#x20; "renderTimeMs": 6,

&#x20; "damagedRects": \[{ "x": 0, "y": 0, "width": 200, "height": 100 }]

}

```

Plus \*\*one\*\* format-specific payload field matching `format`:



1\. \*\*`format: "html"` -> `result.html`\*\*

&#x20;  - `transport`: `"inline-html" | "file-uri"`

&#x20;  - `mode`: `"full" | "fragment" | "patch"`

&#x20;  - `mimeType`: `"text/html"` (default)

&#x20;  - `charset`: `"utf-8"` (default)

&#x20;  - `content`: HTML string (for `inline-html` full/fragment)

&#x20;  - `uri`: `file://...` URI (for `file-uri`)

&#x20;  - `styles`: optional array of CSS strings

&#x20;  - `patches`: optional array of `{"selector": "<css-selector>", "html": "<html-snippet>"}` (for `mode: "patch"`)

&#x20;  - \*Security rule:\* Clients should sandbox HTML (e.g., restricted `<iframe>` / webview CSP) and honor negotiated `html` capabilities (`allowScripts`, `allowExternalUrls`).



2\. \*\*`format: "svg"` -> `result.svg`\*\*

&#x20;  - `transport`: `"inline-svg" | "file-uri"`

&#x20;  - `content`: `<svg ...>...</svg>` string (when `transport` is `"inline-svg"`)

&#x20;  - `uri`: `file://...` URI (when `transport` is `"file-uri"`)



3\. \*\*`format: "png"` -> `result.image`\*\*

&#x20;  - `transport`: `"inline-base64" | "file-uri"`

&#x20;  - `mimeType`: `"image/png"`

&#x20;  - `data`: Base64-encoded PNG bytes (when `transport` is `"inline-base64"`)

&#x20;  - `uri`: `file://...` URI (when `transport` is `"file-uri"`)



4\. \*\*`format: "rgba"` -> `result.image`\*\*

&#x20;  - `transport`: `"shared-memory" | "inline-base64"`

&#x20;  - For `"shared-memory"`:

&#x20;    ```json

&#x20;    {

&#x20;      "transport": "shared-memory",

&#x20;      "handle": "/psp\_shm\_1234\_1",

&#x20;      "offset": 0,

&#x20;      "byteLength": 1920000,

&#x20;      "stride": 3200,

&#x20;      "pixelFormat": "rgba8"

&#x20;    }

&#x20;    ```

&#x20;  - For `"inline-base64"`:

&#x20;    ```json

&#x20;    {

&#x20;      "transport": "inline-base64",

&#x20;      "mimeType": "application/vnd.psp.rgba8",

&#x20;      "data": "<base64-pixels>"

&#x20;    }

&#x20;    ```



\---



\## 7. Server-to-Client Notifications



\### `preview/publishDiagnostics`

Pushes source/layout/render diagnostics for a URI or target:

```json

{

&#x20; "jsonrpc": "2.0",

&#x20; "method": "preview/publishDiagnostics",

&#x20; "params": {

&#x20;   "uri": "file:///workspace/src/main.dsl",

&#x20;   "targetId": "psp://target/doc-1",

&#x20;   "revision": 10,

&#x20;   "diagnostics": \[]

&#x20; }

}

```



\### `preview/didRender`

Optional autonomous render push (e.g., external asset file changed on disk). `params` matches the `preview/render` `result` object.



\### `preview/logMessage`

```json

{

&#x20; "jsonrpc": "2.0",

&#x20; "method": "preview/logMessage",

&#x20; "params": {

&#x20;   "type": 3,

&#x20;   "message": "Rendered revision 10 in 6ms"

&#x20; }

}

```

\- `type`: `1` = Error, `2` = Warning, `3` = Info, `4` = Log.



\---



\## 8. Implementation Checklist for LLMs Generating Code

When generating a PSP client or server from this spec:

1\. Frame all messages with `Content-Length: <byte-length>\\r\\n\\r\\n` over `stdio` unless another transport is specified.

2\. Enforce `preview/initialize` -> `preview/initialized` handshake before rendering.

3\. Negotiate format and transport intersection between `clientCapabilities` and server capabilities, falling back gracefully if a preferred format/transport is unsupported.

4\. Track `revision` numbers and discard stale render responses or out-of-order updates.

5\. Emit `preview/publishDiagnostics` whenever parsing, layout, or asset resolution produces warnings or errors.

