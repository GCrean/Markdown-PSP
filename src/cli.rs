use clap::{Parser, ValueEnum};
use std::path::PathBuf;

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum OutFormat {
    Html,
    Png,
}

#[derive(Parser, Debug)]
#[command(name = "mdpsp", version, about = "Render Markdown (GFM, math, Mermaid) to HTML/PNG; PSP server mode")]
pub struct Cli {
    /// Input Markdown file ('-' or omitted when piped reads stdin)
    #[arg(short, long)]
    pub input: Option<PathBuf>,
    /// Output file (.html or .png); HTML goes to stdout if omitted
    #[arg(short, long)]
    pub output: Option<PathBuf>,
    /// Output format override (inferred from --output extension otherwise)
    #[arg(short, long, value_enum)]
    pub format: Option<OutFormat>,
    /// Theme: light, dark, or a path to a custom CSS file
    #[arg(long, default_value = "light")]
    pub theme: String,
    /// Viewport width in CSS pixels for PNG rendering
    #[arg(long, default_value_t = 1200)]
    pub width: u32,
    /// Device scale factor for PNG rendering
    #[arg(long, default_value_t = 2.0)]
    pub scale: f64,
    /// Embed KaTeX/Mermaid in the output (default)
    #[arg(long, conflicts_with = "cdn")]
    pub offline: bool,
    /// Load KaTeX/Mermaid from a CDN instead of embedding (HTML output only)
    #[arg(long)]
    pub cdn: bool,
    /// Run as a long-lived PSP server (stdio unless --port/--bind is given)
    #[arg(long)]
    pub psp: bool,
    /// PSP TCP port (implies TCP transport)
    #[arg(long)]
    pub port: Option<u16>,
    /// PSP TCP bind address (implies TCP transport)
    #[arg(long)]
    pub bind: Option<String>,
    /// Path to Chrome/Chromium/Edge executable (auto-detected otherwise)
    #[arg(long)]
    pub chrome: Option<PathBuf>,
}

pub const DEFAULT_PORT: u16 = 7878;
pub const DEFAULT_BIND: &str = "127.0.0.1";
