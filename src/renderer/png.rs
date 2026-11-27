//! HTML -> PNG via a shared headless Chromium instance.
use super::RenderError;
use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::emulation::SetDeviceMetricsOverrideParams;
use chromiumoxide::cdp::browser_protocol::page::CaptureScreenshotFormat;
use chromiumoxide::page::ScreenshotParams;
use futures::StreamExt;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;

const MAX_PAGES: usize = 4;
const READY_TIMEOUT: Duration = Duration::from_secs(60);
/// Chrome refuses bitmaps beyond ~16384 device px; clamp the page height accordingly.
const MAX_DEVICE_PX: f64 = 16000.0;

fn sane_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 { scale } else { 1.0 }
}

fn metrics(width: u32, height: i64, scale: f64) -> Result<SetDeviceMetricsOverrideParams, RenderError> {
    SetDeviceMetricsOverrideParams::builder()
        .width(width as i64)
        .height(height)
        .device_scale_factor(scale)
        .mobile(false)
        .build()
        .map_err(err)
}

fn err<E: std::fmt::Display>(e: E) -> RenderError {
    RenderError::Browser(e.to_string())
}

/// Find a Chromium-family browser on any platform.
pub fn find_browser() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("CHROME") {
        if Path::new(&p).exists() {
            return Some(p.into());
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LocalAppData"] {
            if let Ok(base) = std::env::var(var) {
                let base = PathBuf::from(base);
                candidates.push(base.join("Google/Chrome/Application/chrome.exe"));
                candidates.push(base.join("Microsoft/Edge/Application/msedge.exe"));
                candidates.push(base.join("Chromium/Application/chrome.exe"));
            }
        }
    } else if cfg!(target_os = "macos") {
        for p in [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        ] {
            candidates.push(p.into());
        }
    } else {
        for name in ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "microsoft-edge"] {
            for dir in std::env::var("PATH").unwrap_or_default().split(':') {
                candidates.push(Path::new(dir).join(name));
            }
        }
    }
    candidates.into_iter().find(|p| p.exists())
}

/// A long-lived browser plus a semaphore bounding concurrent pages.
pub struct PngRenderer {
    browser: Browser,
    permits: Semaphore,
    handler: JoinHandle<()>,
}

impl PngRenderer {
    pub async fn launch(chrome: Option<&Path>) -> Result<Self, RenderError> {
        let exe = chrome.map(Path::to_path_buf).or_else(find_browser).ok_or_else(|| {
            RenderError::Browser(
                "no Chrome/Chromium/Edge found; install one, set CHROME, or pass --chrome".into(),
            )
        })?;
        let profile = tempfile::Builder::new().prefix("mdpsp-profile-").tempdir()?;
        let cfg = BrowserConfig::builder()
            .chrome_executable(exe)
            .user_data_dir(profile.path())
            .no_sandbox()
            .arg("--hide-scrollbars")
            .arg("--font-render-hinting=none")
            .arg("--allow-file-access-from-files")
            .build()
            .map_err(err)?;
        let (browser, mut handler) = Browser::launch(cfg).await.map_err(err)?;
        let handler = tokio::spawn(async move {
            let _keep = profile; // profile dir lives as long as the event loop
            while let Some(ev) = handler.next().await {
                // Newer Chrome builds emit CDP messages chromiumoxide cannot decode;
                // those are non-fatal, so keep pumping events.
                if let Err(e) = ev {
                    tracing::debug!("ignoring CDP handler error: {e}");
                }
            }
        });
        Ok(Self { browser, permits: Semaphore::new(MAX_PAGES), handler })
    }

    /// Render a complete HTML document to PNG bytes. Waits for KaTeX/Mermaid
    /// (`window.__renderDone`) and fonts, then captures the full document height.
    pub async fn render(&self, html: &str, width: u32, scale: f64) -> Result<Vec<u8>, RenderError> {
        let _permit = self.permits.acquire().await.map_err(err)?;
        let page = self.browser.new_page("about:blank").await.map_err(err)?;
        let result = self.capture(&page, html, width, scale).await;
        let _ = page.close().await;
        result
    }

    /// Load `html` into the page and wait until KaTeX/Mermaid/fonts are done.
    async fn load(
        &self,
        page: &chromiumoxide::Page,
        html: &str,
        width: u32,
        scale: f64,
    ) -> Result<(), RenderError> {
        page.execute(metrics(width, 800, scale)?).await.map_err(err)?;
        page.set_content(html).await.map_err(err)?;

        // Explicit readiness check: wait for the page's own completion flag.
        let wait = async {
            loop {
                let done: bool = page
                    .evaluate("window.__renderDone === true")
                    .await
                    .map_err(err)?
                    .into_value()
                    .unwrap_or(false);
                if done {
                    return Ok::<(), RenderError>(());
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::time::timeout(READY_TIMEOUT, wait)
            .await
            .map_err(|_| RenderError::Browser("timed out waiting for Mermaid/KaTeX".into()))??;

        if let Ok(v) = page.evaluate("window.__renderError || null").await {
            if let Ok(Some(msg)) = v.into_value::<Option<String>>() {
                tracing::warn!("page reported render error: {msg}");
            }
        }
        Ok(())
    }

    async fn capture(
        &self,
        page: &chromiumoxide::Page,
        html: &str,
        width: u32,
        scale: f64,
    ) -> Result<Vec<u8>, RenderError> {
        let scale = sane_scale(scale);
        self.load(page, html, width, scale).await?;

        // Size the viewport to the full document height.
        let mut height: f64 = page
            .evaluate("Math.ceil(Math.max(document.documentElement.scrollHeight, document.body.scrollHeight))")
            .await
            .map_err(err)?
            .into_value()
            .map_err(err)?;
        height = height.clamp(1.0, (MAX_DEVICE_PX / scale).floor());
        page.execute(metrics(width, height as i64, scale)?).await.map_err(err)?;
        // Let layout settle after the resize (images, reflow).
        page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
            .await
            .map_err(err)?;

        page.screenshot(ScreenshotParams::builder().format(CaptureScreenshotFormat::Png).build())
            .await
            .map_err(err)
    }

    /// Run the page's scripts and return the resulting DOM as static HTML
    /// (no `<script>` tags), for clients that do not allow scripts.
    pub async fn render_static_html(&self, html: &str, width: u32) -> Result<String, RenderError> {
        let _permit = self.permits.acquire().await.map_err(err)?;
        let page = self.browser.new_page("about:blank").await.map_err(err)?;
        let result = async {
            self.load(&page, html, width, 1.0).await?;
            page.evaluate("document.querySelectorAll('script').forEach(s => s.remove())")
                .await
                .map_err(err)?;
            let dom = page.content().await.map_err(err)?;
            Ok(dom)
        }
        .await;
        let _ = page.close().await;
        result
    }

    pub async fn shutdown(mut self) {
        let _ = self.browser.close().await;
        let _ = self.browser.wait().await;
        self.handler.abort();
    }
}
