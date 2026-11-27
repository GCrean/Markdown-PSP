//! Markdown -> self-contained HTML pipeline.
pub mod png;

use comrak::plugins::syntect::SyntectAdapterBuilder;
use comrak::{markdown_to_html_with_plugins, options, Options};

const MERMAID_JS: &str = include_str!("../../assets/mermaid.min.js");
const KATEX_JS: &str = include_str!("../../assets/katex.min.js");
const KATEX_CSS: &str = include_str!("../../assets/katex.inline.css");
const BASE_CSS: &str = include_str!("../../assets/markdown.css");

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("browser error: {0}")]
    Browser(String),
    #[error("{0}")]
    Other(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Theme {
    Light,
    Dark,
    Custom(String),
}

impl Theme {
    /// "light", "dark", "high-contrast" (mapped to dark), or a CSS file path.
    pub fn parse(s: &str) -> Result<Self, RenderError> {
        match s {
            "light" => Ok(Theme::Light),
            "dark" | "high-contrast" => Ok(Theme::Dark),
            path => Ok(Theme::Custom(std::fs::read_to_string(path)?)),
        }
    }
    fn is_dark(&self) -> bool {
        matches!(self, Theme::Dark)
    }
}

#[derive(Clone, Debug)]
pub struct HtmlOptions {
    pub theme: Theme,
    /// Embed JS/CSS (true) or reference a CDN (false).
    pub offline: bool,
    /// Emit <script> tags (math + mermaid).
    pub scripts: bool,
}

impl Default for HtmlOptions {
    fn default() -> Self {
        Self { theme: Theme::Light, offline: true, scripts: true }
    }
}

fn comrak_options() -> Options<'static> {
    let mut o = Options::default();
    o.extension.table = true;
    o.extension.strikethrough = true;
    o.extension.tasklist = true;
    o.extension.footnotes = true;
    o.extension.autolink = true;
    o.extension.math_dollars = true;
    o.render.r#unsafe = true; // allow raw inline HTML as in GitHub-flavoured docs
    o
}

/// Convert Markdown to an HTML body fragment (no <html> wrapper).
pub fn markdown_to_body(md: &str, theme: &Theme) -> String {
    let adapter = SyntectAdapterBuilder::new()
        .theme(if theme.is_dark() { "base16-ocean.dark" } else { "InspiredGitHub" })
        .build();
    let mut plugins = options::Plugins::default();
    plugins.render.codefence_syntax_highlighter = Some(&adapter);
    let html = markdown_to_html_with_plugins(md, &comrak_options(), &plugins);
    convert_mermaid(&html)
}

/// Turn `<pre ...><code class="language-mermaid">SRC</code></pre>` into `<pre class="mermaid">SRC</pre>`.
fn convert_mermaid(html: &str) -> String {
    let marker = "language-mermaid";
    let end_tag = "</code></pre>";
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(m) = rest.find(marker) {
        let Some(pre_start) = rest[..m].rfind("<pre") else { break };
        let Some(e) = rest[m..].find('>') else { break };
        let code_open_end = m + e + 1;
        let Some(close) = rest[code_open_end..].find(end_tag) else { break };
        let plain = strip_tags(&rest[code_open_end..code_open_end + close]);
        out.push_str(&rest[..pre_start]);
        out.push_str("<pre class=\"mermaid\">");
        out.push_str(&plain);
        out.push_str("</pre>");
        rest = &rest[code_open_end + close + end_tag.len()..];
    }
    out.push_str(rest);
    out
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// Full standalone HTML document. The page sets `window.__renderDone = true`
/// once KaTeX and Mermaid have finished (used by the PNG capture).
pub fn markdown_to_html(md: &str, opts: &HtmlOptions) -> String {
    let body = markdown_to_body(md, &opts.theme);
    let theme_css = match &opts.theme {
        Theme::Custom(css) => css.as_str(),
        _ => "",
    };
    let dark = opts.theme.is_dark();

    let (katex_css, scripts) = if !opts.scripts {
        (String::new(), String::new())
    } else if opts.offline {
        (
            format!("<style>{KATEX_CSS}</style>"),
            format!(
                "<script>{MERMAID_JS}</script>\n<script>{KATEX_JS}</script>\n<script>{}</script>",
                init_script(dark)
            ),
        )
    } else {
        (
            "<link rel=\"stylesheet\" href=\"https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/katex.min.css\">".into(),
            format!(
                "<script src=\"https://cdn.jsdelivr.net/npm/mermaid@11/dist/mermaid.min.js\"></script>\n<script src=\"https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/katex.min.js\"></script>\n<script>{}</script>",
                init_script(dark)
            ),
        )
    };
    let cls = if dark { "dark" } else { "light" };
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\" class=\"{cls}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Preview</title>\n<style>{BASE_CSS}</style>\n{katex_css}\n<style>{theme_css}</style>\n</head>\n<body>\n<article class=\"markdown-body\">\n{body}\n</article>\n{scripts}\n</body>\n</html>\n"
    )
}

fn init_script(dark: bool) -> String {
    let theme = if dark { "dark" } else { "default" };
    format!(
        r#"(function(){{
window.__renderDone=false;
async function run(){{
  try{{
    document.querySelectorAll('[data-math-style]').forEach(function(el){{
      try{{ katex.render(el.textContent,el,{{displayMode:el.getAttribute('data-math-style')==='display',throwOnError:false}}); }}catch(e){{ el.classList.add('math-error'); }}
    }});
    if(window.mermaid){{
      mermaid.initialize({{startOnLoad:false,theme:'{theme}',securityLevel:'loose'}});
      await mermaid.run({{querySelector:'pre.mermaid'}});
    }}
    if(document.fonts&&document.fonts.ready) await document.fonts.ready;
  }}catch(e){{ console.error(e); window.__renderError=String(e); }}
  window.__renderDone=true;
}}
if(document.readyState==='loading') document.addEventListener('DOMContentLoaded',run); else run();
}})();"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gfm_features() {
        let b = markdown_to_body("| a | b |\n|---|---|\n| 1 | 2 |\n\n- [x] done\n\n~~gone~~ https://example.com\n", &Theme::Light);
        assert!(b.contains("<table>"));
        assert!(b.contains("checkbox"));
        assert!(b.contains("<del>"));
        assert!(b.contains("<a href=\"https://example.com\""));
    }

    #[test]
    fn math_spans() {
        let b = markdown_to_body("inline $x^2$ and\n\n$$\\sum_i i$$\n", &Theme::Light);
        assert!(b.contains("data-math-style=\"inline\""), "{b}");
        assert!(b.contains("data-math-style=\"display\""), "{b}");
    }

    #[test]
    fn mermaid_block_converted() {
        let b = markdown_to_body("```mermaid\ngraph TD; A-->B;\n```\n", &Theme::Light);
        assert!(b.contains("<pre class=\"mermaid\">graph TD; A--&gt;B;"), "{b}");
        assert!(!b.contains("language-mermaid"));
    }

    #[test]
    fn code_highlighted() {
        let b = markdown_to_body("```rust\nfn main() {}\n```\n", &Theme::Light);
        assert!(b.contains("style=\"color"), "{b}");
    }

    #[test]
    fn document_has_assets_offline() {
        let h = markdown_to_html("# Hi", &HtmlOptions::default());
        assert!(h.contains("__renderDone") && h.contains("katex") && !h.contains("cdn.jsdelivr"));
        let c = markdown_to_html("# Hi", &HtmlOptions { offline: false, ..Default::default() });
        assert!(c.contains("cdn.jsdelivr"));
    }
}
