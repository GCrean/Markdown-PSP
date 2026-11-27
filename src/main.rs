mod cli;
mod psp;
mod renderer;

use anyhow::{bail, Context, Result};
use clap::Parser;
use cli::{Cli, OutFormat, DEFAULT_BIND, DEFAULT_PORT};
use renderer::{png::PngRenderer, HtmlOptions, Theme};
use std::io::{IsTerminal, Read};
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    // Logs always go to stderr: in PSP stdio mode stdout carries only framed messages.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,chromiumoxide::conn=off,chromiumoxide::handler=off")),
        )
        .init();

    let cli = Cli::parse();
    if cli.psp {
        run_psp(cli).await
    } else {
        run_batch(cli).await
    }
}

async fn run_psp(cli: Cli) -> Result<()> {
    let engine = Arc::new(psp::Engine::new(cli.chrome.clone()));
    let code = if cli.port.is_some() || cli.bind.is_some() {
        let addr = format!(
            "{}:{}",
            cli.bind.as_deref().unwrap_or(DEFAULT_BIND),
            cli.port.unwrap_or(DEFAULT_PORT)
        );
        psp::serve_tcp(&addr, engine.clone()).await?;
        0
    } else {
        psp::serve_stdio(engine.clone()).await
    };
    if let Ok(engine) = Arc::try_unwrap(engine) {
        engine.shutdown().await;
    }
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}

async fn run_batch(cli: Cli) -> Result<()> {
    let md = read_input(&cli)?;
    let format = match (cli.format, &cli.output) {
        (Some(f), _) => f,
        (None, Some(p)) => match p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
            Some("png") => OutFormat::Png,
            Some("html") | Some("htm") => OutFormat::Html,
            _ => bail!("cannot infer format from {}; use --format", p.display()),
        },
        (None, None) => OutFormat::Html,
    };
    let opts = HtmlOptions {
        theme: Theme::parse(&cli.theme).with_context(|| format!("loading theme '{}'", cli.theme))?,
        offline: !cli.cdn,
        scripts: true,
    };
    match format {
        OutFormat::Html => {
            let html = renderer::markdown_to_html(&md, &opts);
            match &cli.output {
                Some(p) => std::fs::write(p, html).with_context(|| format!("writing {}", p.display()))?,
                None => print!("{html}"),
            }
        }
        OutFormat::Png => {
            let Some(out) = &cli.output else { bail!("PNG output requires --output") };
            // PNG capture must work without network: always embed the runtimes.
            let html = renderer::markdown_to_html(&md, &HtmlOptions { offline: true, ..opts });
            let r = PngRenderer::launch(cli.chrome.as_deref()).await?;
            let bytes = r.render(&html, cli.width, cli.scale).await;
            r.shutdown().await;
            std::fs::write(out, bytes?).with_context(|| format!("writing {}", out.display()))?;
        }
    }
    Ok(())
}

fn read_input(cli: &Cli) -> Result<String> {
    match &cli.input {
        Some(p) if p.as_os_str() != "-" => {
            std::fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))
        }
        _ => {
            if cli.input.is_none() && std::io::stdin().is_terminal() {
                bail!("no input: pass --input <PATH> or pipe Markdown on stdin");
            }
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s).context("reading stdin")?;
            Ok(s)
        }
    }
}
