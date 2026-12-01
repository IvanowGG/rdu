//! Command-line interface.

use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::time::Instant;

use clap::{Parser, ValueEnum};
use globset::{Glob, GlobSet, GlobSetBuilder};

use crate::render::{self, JsonFile, JsonReport, TreeOptions};
use crate::scan::{self, ScanOptions, SortKey};
use crate::size;

/// A parallel `du` replacement that shows the biggest folders and files as a
/// sorted tree with size bars.
#[derive(Debug, Parser)]
#[command(name = "rdu", bin_name = "rdu", version, about, long_about = None)]
pub struct Args {
    /// Directory (or file) to analyse.
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// How many levels below PATH to show.
    #[arg(short, long, default_value_t = 3)]
    pub depth: usize,

    /// Maximum entries shown per directory; the rest are folded into one row.
    #[arg(short = 'n', long, default_value_t = 10)]
    pub limit: usize,

    /// Also list the N largest files anywhere below PATH.
    #[arg(short, long, value_name = "N")]
    pub top: Option<usize>,

    /// Only list the largest files (implies --top 20 if --top is not given).
    #[arg(long)]
    pub files_only: bool,

    /// Skip entries matching this glob (repeatable), e.g. -e target -e '*.log'.
    #[arg(short, long = "exclude", value_name = "GLOB")]
    pub exclude: Vec<String>,

    /// Skip hidden entries (names starting with a dot).
    #[arg(short = 'H', long)]
    pub no_hidden: bool,

    /// Fold entries smaller than this size, e.g. 1M or 500K.
    #[arg(short, long, value_name = "SIZE", value_parser = size::parse)]
    pub min_size: Option<u64>,

    /// Width of the size bars in cells (0 hides them).
    #[arg(long, default_value_t = 20)]
    pub bar_width: usize,

    /// When to use colors.
    #[arg(long, value_enum, default_value_t = ColorChoice::Auto)]
    pub color: ColorChoice,

    /// Print JSON instead of a tree.
    #[arg(long)]
    pub json: bool,

    /// Number of worker threads (default: number of CPUs).
    #[arg(short = 'j', long)]
    pub threads: Option<usize>,

    /// Order of entries inside each directory.
    #[arg(short, long, value_enum, default_value_t = SortArg::Size)]
    pub sort: SortArg,

    /// Also show total size per file extension (top N, default 10).
    #[arg(short = 'x', long, value_name = "N", num_args = 0..=1, default_missing_value = "10")]
    pub by_ext: Option<usize>,
}

/// The `--sort` setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SortArg {
    /// Largest first.
    Size,
    /// Alphabetical.
    Name,
    /// Most files first.
    Files,
}

impl From<SortArg> for SortKey {
    fn from(s: SortArg) -> Self {
        match s {
            SortArg::Size => SortKey::Size,
            SortArg::Name => SortKey::Name,
            SortArg::Files => SortKey::Files,
        }
    }
}

/// The `--color` setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ColorChoice {
    Auto,
    Always,
    Never,
}

impl ColorChoice {
    fn enabled(self) -> bool {
        match self {
            ColorChoice::Always => true,
            ColorChoice::Never => false,
            ColorChoice::Auto => {
                std::env::var_os("NO_COLOR").is_none() && std::io::stdout().is_terminal()
            }
        }
    }
}

fn build_globs(patterns: &[String]) -> Result<Option<GlobSet>, String> {
    if patterns.is_empty() {
        return Ok(None);
    }
    let mut builder = GlobSetBuilder::new();
    for p in patterns {
        let glob = Glob::new(p).map_err(|e| format!("invalid --exclude pattern {p:?}: {e}"))?;
        builder.add(glob);
    }
    builder
        .build()
        .map(Some)
        .map_err(|e| format!("invalid --exclude patterns: {e}"))
}

/// Runs rdu with parsed arguments, writing results to `out`.
pub fn run(args: &Args, out: &mut dyn Write) -> Result<(), String> {
    let opts = ScanOptions {
        exclude: build_globs(&args.exclude)?,
        skip_hidden: args.no_hidden,
    };

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(args.threads.unwrap_or(0))
        .build()
        .map_err(|e| e.to_string())?;

    let started = Instant::now();
    let (mut root, stats) = pool
        .install(|| scan::scan(&args.path, &opts))
        .map_err(|e| e.to_string())?;
    let elapsed = started.elapsed().as_millis();
    let errors = stats.errors.load(std::sync::atomic::Ordering::Relaxed);
    let excluded = stats.excluded.load(std::sync::atomic::Ordering::Relaxed);
    let hardlinks = stats.hardlinks.load(std::sync::atomic::Ordering::Relaxed);
    if args.sort != SortArg::Size {
        scan::sort_tree(&mut root, args.sort.into());
    }
    let ext_stats = args.by_ext.map(|n| {
        let mut stats = scan::by_extension(&root);
        stats.truncate(n);
        stats
    });

    let top_n = match (args.top, args.files_only) {
        (Some(n), _) => Some(n),
        (None, true) => Some(20),
        (None, false) => None,
    };
    let base = if root.is_dir() {
        args.path.clone()
    } else {
        args.path.parent().map(PathBuf::from).unwrap_or_default()
    };
    let root_label = args.path.display().to_string();

    if args.json {
        let top = top_n.map(|n| {
            scan::largest_files(&root, n)
                .into_iter()
                .map(|f| JsonFile {
                    path: f
                        .path
                        .strip_prefix(&base)
                        .unwrap_or(&f.path)
                        .display()
                        .to_string()
                        .replace('\\', "/"),
                    size: f.size,
                })
                .collect()
        });
        let depth = if args.files_only { 0 } else { args.depth };
        let report = JsonReport {
            root: root_label,
            size: root.size,
            size_human: size::human(root.size),
            files: root.files,
            errors,
            excluded,
            hardlinks,
            tree: render::prune(&root, depth, args.limit, args.min_size.unwrap_or(0)),
            top,
            extensions: ext_stats,
        };
        let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
        writeln!(out, "{json}").map_err(|e| e.to_string())?;
        return Ok(());
    }

    let color = args.color.enabled();
    let mut text = String::new();
    if !args.files_only {
        let tree_opts = TreeOptions {
            depth: args.depth,
            limit: args.limit,
            min_size: args.min_size.unwrap_or(0),
            bar_width: args.bar_width,
            color,
        };
        text.push_str(&render::tree(&root, &root_label, &tree_opts));
    }
    if let Some(n) = top_n {
        if !text.is_empty() {
            text.push('\n');
        }
        let files = scan::largest_files(&root, n);
        text.push_str(&format!("Largest {} files:\n", files.len()));
        text.push_str(&render::top_files(&files, &base, root.size, color));
    }
    if let Some(stats) = &ext_stats {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str("Size by file type:\n");
        text.push_str(&render::extensions(stats, root.size, args.bar_width, color));
    }
    text.push('\n');
    text.push_str(&render::summary(
        &root, errors, excluded, hardlinks, elapsed,
    ));
    text.push('\n');
    out.write_all(text.as_bytes()).map_err(|e| e.to_string())
}
