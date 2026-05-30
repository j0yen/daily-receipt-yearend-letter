//! yearend-letter — year-end thermal strip CLI.
//!
//! Subcommands:
//! - `compose <year>` — compose the year-end letter (API call or cache hit).
//! - `print <year>` — send the composed strip to the thermal printer.
//! - `ls` — list past year-end letters.

#![deny(unsafe_code)]
#![deny(missing_docs)]
#![deny(unused_must_use)]
#![warn(unreachable_pub)]
// Allow print_stdout in main.rs — that's the CLI output surface.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use yearend_letter::{api, intake, prompt, render_png, render_strip, validate};

/// Default output directory base.
fn default_out_base() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_owned());
    PathBuf::from(home)
        .join("wintermute")
        .join("daily-receipt")
        .join("yearend")
}

/// Default cadence data root directory.
fn default_cadence_root() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_owned());
    PathBuf::from(home).join("wintermute").join("cadence").join("data")
}

/// Default voice profile path.
fn default_voice_path() -> PathBuf {
    // Resolve relative to the binary's location — fallback to CWD.
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let exe_dir = exe.parent().unwrap_or_else(|| std::path::Path::new("."));
    // Walk up to find voices/past-claude-yearend.toml next to the src tree.
    let candidates = [
        exe_dir
            .join("voices")
            .join("past-claude-yearend.toml"),
        PathBuf::from("voices").join("past-claude-yearend.toml"),
    ];
    candidates
        .into_iter()
        .find(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from("voices/past-claude-yearend.toml"))
}

// ──── CLI definition ─────────────────────────────────────────────────────────

/// Year-end thermal strip for the daily-receipt ritual.
///
/// Composes and optionally prints a longer thermal strip on December 31.
/// The voice is the same past-Claude / future-Claude narrator as the daily
/// haikus and confidant's weekly letters.
#[derive(Parser, Debug)]
#[command(name = "yearend-letter", version, about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Compose the year-end letter for a given year.
    Compose(ComposeArgs),
    /// Print the already-composed strip for a given year.
    Print(PrintArgs),
    /// List past year-end letters.
    Ls(LsArgs),
}

/// Arguments for the `compose` subcommand.
#[derive(Parser, Debug)]
struct ComposeArgs {
    /// The year to compose the letter for (e.g. 2026).
    year: u32,
    /// Print the assembled prompt to stdout and exit without calling the API.
    #[arg(long)]
    dry_run: bool,
    /// Voice profile to use.
    #[arg(long, default_value = "past-claude")]
    voice: String,
    /// Output directory base (default: ~/wintermute/daily-receipt/yearend).
    #[arg(long)]
    out_dir: Option<PathBuf>,
    /// Force a new API call even if letter.md already exists; archives the
    /// previous letter.md to letter.md.rolled-<N>.
    #[arg(long)]
    re_roll: bool,
    /// Model override for the Anthropic API.
    #[arg(long)]
    model: Option<String>,
    /// Cadence data root (default: ~/wintermute/cadence/data).
    #[arg(long)]
    cadence_root: Option<PathBuf>,
}

/// Arguments for the `print` subcommand.
#[derive(Parser, Debug)]
struct PrintArgs {
    /// The year whose strip to print.
    year: u32,
    /// Output directory base.
    #[arg(long)]
    out_dir: Option<PathBuf>,
    /// Printer device path.
    #[arg(long, default_value = "/dev/usb/lp0")]
    printer: PathBuf,
}

/// Arguments for the `ls` subcommand.
#[derive(Parser, Debug)]
struct LsArgs {
    /// Output directory base.
    #[arg(long)]
    out_dir: Option<PathBuf>,
    /// Emit JSON output.
    #[arg(long)]
    json: bool,
}

// ──── Main ────────────────────────────────────────────────────────────────────

fn main() {
    let cli = Cli::parse();
    let result = match cli.cmd {
        Command::Compose(args) => run_compose(args),
        Command::Print(args) => run_print(args),
        Command::Ls(args) => run_ls(args),
    };
    match result {
        Ok(()) => {}
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(e.exit_code());
        }
    }
}

// ──── Error type ─────────────────────────────────────────────────────────────

/// Application-level error with an associated exit code.
#[derive(Debug)]
enum AppError {
    /// Validation error (AC3 contract: exit 3).
    Validation(String),
    /// API call failed.
    Api(String),
    /// IO error.
    Io(String),
    /// Other error.
    Other(String),
}

impl AppError {
    const fn exit_code(&self) -> i32 {
        match self {
            Self::Validation(_) => 3,
            Self::Api(_) | Self::Io(_) | Self::Other(_) => 1,
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Validation(msg) => write!(f, "validation error: {msg}"),
            Self::Api(msg) => write!(f, "API error: {msg}"),
            Self::Io(msg) => write!(f, "IO error: {msg}"),
            Self::Other(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for AppError {}

// ──── Compose ────────────────────────────────────────────────────────────────

fn run_compose(args: ComposeArgs) -> Result<(), AppError> {
    let out_base = args.out_dir.unwrap_or_else(default_out_base);
    let year_dir = out_base.join(args.year.to_string());
    let letter_path = year_dir.join("letter.md");

    // ── Cache-hit path (AC7) ──────────────────────────────────────────────
    if letter_path.exists() && !args.re_roll && !args.dry_run {
        println!("cached: {}", letter_path.display());
        return Ok(());
    }

    // ── Re-roll: archive previous letter ─────────────────────────────────
    if letter_path.exists() && args.re_roll {
        let rolled = find_rolled_name(&letter_path)?;
        std::fs::rename(&letter_path, &rolled).map_err(|e| {
            AppError::Io(format!(
                "failed to archive {}: {e}",
                letter_path.display()
            ))
        })?;
    }

    // ── Load cadence records ──────────────────────────────────────────────
    let cadence_root = args.cadence_root.unwrap_or_else(default_cadence_root);
    let year_intake = intake::load_year(args.year, &cadence_root);

    // ── Assemble prompt ───────────────────────────────────────────────────
    let voice_path = default_voice_path();
    let assembled = prompt::assemble(args.year, &year_intake, &voice_path)
        .map_err(|e| AppError::Other(format!("prompt assembly failed: {e}")))?;

    // ── Dry-run: print prompt and exit ────────────────────────────────────
    if args.dry_run {
        println!("{}", assembled.plain_text);
        return Ok(());
    }

    // ── Call the API ──────────────────────────────────────────────────────
    let (raw_text, api_meta) =
        api::call(&assembled, args.model.as_deref()).map_err(|e| AppError::Api(e.to_string()))?;

    // ── Validate the response ─────────────────────────────────────────────
    let letter = validate::validate(&raw_text).map_err(|e| {
        // AC3: write nothing, print violation to stderr, exit 3.
        AppError::Validation(e.message)
    })?;

    // ── Write outputs ─────────────────────────────────────────────────────
    std::fs::create_dir_all(&year_dir)
        .map_err(|e| AppError::Io(format!("create_dir_all {year_dir:?}: {e}")))?;

    // letter.md
    std::fs::write(&letter_path, letter.raw.as_bytes())
        .map_err(|e| AppError::Io(format!("write letter.md: {e}")))?;

    // strip.escpos
    let escpos_bytes = render_strip::render(&letter);
    let escpos_path = year_dir.join("strip.escpos");
    std::fs::write(&escpos_path, &escpos_bytes)
        .map_err(|e| AppError::Io(format!("write strip.escpos: {e}")))?;

    // strip.png
    let png_path = year_dir.join("strip.png");
    render_png::render_to_file(&letter, &png_path)
        .map_err(|e| AppError::Io(format!("write strip.png: {e}")))?;

    // prompt.txt
    let prompt_path = year_dir.join("prompt.txt");
    std::fs::write(&prompt_path, assembled.plain_text.as_bytes())
        .map_err(|e| AppError::Io(format!("write prompt.txt: {e}")))?;

    // meta.json
    let meta = LetterMeta {
        model_id: api_meta.model.clone(),
        composed_at: chrono::Utc::now().to_rfc3339(),
        input_tokens: api_meta.input_tokens,
        output_tokens: api_meta.output_tokens,
        source_ulids: year_intake.source_ulids.clone(),
        title: letter.title.clone(),
    };
    let meta_json = serde_json::to_string_pretty(&meta)
        .map_err(|e| AppError::Other(format!("serialize meta: {e}")))?;
    let meta_path = year_dir.join("meta.json");
    std::fs::write(&meta_path, meta_json.as_bytes())
        .map_err(|e| AppError::Io(format!("write meta.json: {e}")))?;

    // ── Emit cadence record ───────────────────────────────────────────────
    emit_cadence_record(args.year, &letter.title, &letter_path, &year_intake.source_ulids);

    println!("composed: {}", year_dir.display());
    Ok(())
}

/// Metadata written to meta.json after a successful compose.
#[derive(Debug, Serialize, Deserialize)]
struct LetterMeta {
    /// Model that generated the letter.
    pub model_id: String,
    /// RFC 3339 timestamp of composition.
    pub composed_at: String,
    /// Approximate input token count.
    pub input_tokens: u32,
    /// Approximate output token count.
    pub output_tokens: u32,
    /// ULIDs of cadence records fed as sources.
    pub source_ulids: Vec<String>,
    /// Title of the letter.
    pub title: String,
}

/// Find the next available rolled filename for `letter.md`.
fn find_rolled_name(base: &std::path::Path) -> Result<PathBuf, AppError> {
    for i in 0u32..1000 {
        let candidate = base.with_extension(format!("md.rolled-{i}"));
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(AppError::Other(
        "too many rolled-back letters; manual cleanup required".to_owned(),
    ))
}

/// Attempt to emit a yearly cadence record via the `cadence` CLI.
///
/// Best-effort: if the CLI is absent, logs a warning and continues.
fn emit_cadence_record(year: u32, title: &str, letter_path: &std::path::Path, source_ulids: &[String]) {
    let sources = source_ulids.join(",");
    let mut cmd = std::process::Command::new("cadence");
    let _ = cmd
        .args([
            "record",
            "yearly",
            "--produced-by",
            "yearend-letter",
            "--path",
            &letter_path.to_string_lossy(),
            "--summary",
            title,
        ]);
    if !sources.is_empty() {
        let _ = cmd.args(["--sources", &sources]);
    }
    match cmd.output() {
        Ok(out) if out.status.success() => {}
        Ok(out) => {
            eprintln!(
                "warning: cadence record yearly failed (exit {:?}): {}",
                out.status.code(),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("warning: cadence CLI not found; skipping yearly record emit for {year}");
        }
        Err(e) => {
            eprintln!("warning: cadence record yearly error: {e}");
        }
    }
}

// ──── Print ───────────────────────────────────────────────────────────────────

fn run_print(args: PrintArgs) -> Result<(), AppError> {
    let out_base = args.out_dir.unwrap_or_else(default_out_base);
    let escpos_path = out_base.join(args.year.to_string()).join("strip.escpos");

    if !escpos_path.exists() {
        return Err(AppError::Other(format!(
            "no composed strip found for {}; run `compose {}` first",
            args.year, args.year
        )));
    }

    let bytes = std::fs::read(&escpos_path)
        .map_err(|e| AppError::Io(format!("read strip.escpos: {e}")))?;

    let mut dev = std::fs::OpenOptions::new()
        .write(true)
        .open(&args.printer)
        .map_err(|e| AppError::Io(format!("open {:?}: {e}", args.printer)))?;
    {
        use std::io::Write as _;
        dev.write_all(&bytes)
            .map_err(|e| AppError::Io(format!("write to printer: {e}")))?;
        dev.flush()
            .map_err(|e| AppError::Io(format!("flush printer: {e}")))?;
    }

    println!("printed: {} → {}", escpos_path.display(), args.printer.display());
    Ok(())
}

// ──── Ls ──────────────────────────────────────────────────────────────────────

/// A single entry in the `ls --json` output.
#[derive(Debug, Serialize)]
struct LsEntry {
    /// The year.
    pub year: u32,
    /// Title extracted from meta.json (or "(untitled)" if absent).
    pub title: String,
    /// ISO 8601 timestamp of composition from meta.json.
    pub composed_at: String,
    /// Byte size of letter.md.
    pub byte_size_md: u64,
    /// Byte size of strip.escpos.
    pub byte_size_escpos: u64,
}

fn run_ls(args: LsArgs) -> Result<(), AppError> {
    let out_base = args.out_dir.unwrap_or_else(default_out_base);

    let mut entries: Vec<LsEntry> = Vec::new();

    if out_base.exists() {
        let dir_entries = std::fs::read_dir(&out_base)
            .map_err(|e| AppError::Io(format!("read_dir {out_base:?}: {e}")))?;
        let mut year_dirs: Vec<PathBuf> = dir_entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        year_dirs.sort();

        for year_dir in year_dirs {
            let year_str = year_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            let Ok(year) = year_str.parse::<u32>() else {
                continue;
            };
            let letter_path = year_dir.join("letter.md");
            let escpos_path = year_dir.join("strip.escpos");
            let meta_path = year_dir.join("meta.json");

            if !letter_path.exists() {
                continue;
            }

            let byte_size_md = std::fs::metadata(&letter_path)
                .map(|m| m.len())
                .unwrap_or(0);
            let byte_size_escpos = std::fs::metadata(&escpos_path)
                .map(|m| m.len())
                .unwrap_or(0);

            let (title, composed_at) = if meta_path.exists() {
                match std::fs::read_to_string(&meta_path)
                    .ok()
                    .and_then(|s| serde_json::from_str::<LetterMeta>(&s).ok())
                {
                    Some(meta) => (meta.title, meta.composed_at),
                    None => ("(untitled)".to_owned(), String::new()),
                }
            } else {
                ("(untitled)".to_owned(), String::new())
            };

            entries.push(LsEntry {
                year,
                title,
                composed_at,
                byte_size_md,
                byte_size_escpos,
            });
        }
    }

    if args.json {
        let json = serde_json::to_string_pretty(&entries)
            .map_err(|e| AppError::Other(format!("serialize ls entries: {e}")))?;
        println!("{json}");
    } else {
        if entries.is_empty() {
            println!("no year-end letters found in {}", out_base.display());
        }
        for entry in &entries {
            println!(
                "{}: {} ({} bytes md, {} bytes escpos)",
                entry.year, entry.title, entry.byte_size_md, entry.byte_size_escpos
            );
        }
    }
    Ok(())
}
