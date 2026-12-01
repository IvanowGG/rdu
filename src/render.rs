//! Text and JSON rendering of scan results.

use std::fmt::Write as _;
use std::path::Path;

use serde::Serialize;

use crate::scan::{ExtStat, Kind, Node};
use crate::size::{human, thousands};

/// How the tree should be drawn.
#[derive(Debug, Clone)]
pub struct TreeOptions {
    /// Maximum depth below the root to show (0 = root only).
    pub depth: usize,
    /// Maximum children shown per directory; the rest are folded into one row.
    pub limit: usize,
    /// Entries smaller than this are folded into the "more" row.
    pub min_size: u64,
    /// Width of the size bar in cells (0 disables bars).
    pub bar_width: usize,
    /// Emit ANSI colors.
    pub color: bool,
}

impl Default for TreeOptions {
    fn default() -> Self {
        Self {
            depth: 3,
            limit: 10,
            min_size: 0,
            bar_width: 20,
            color: false,
        }
    }
}

const BLUE_BOLD: &str = "\x1b[1;34m";
const CYAN: &str = "\x1b[36m";
const DIM: &str = "\x1b[90m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const RED: &str = "\x1b[31m";
const RESET: &str = "\x1b[0m";

fn paint(text: &str, code: &str, color: bool) -> String {
    if color {
        format!("{code}{text}{RESET}")
    } else {
        text.to_string()
    }
}

/// Percentage of `part` in `total`, safe for empty totals.
pub fn percent(part: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        part as f64 * 100.0 / total as f64
    }
}

/// Draws a bar of up to `width` cells using eighth-block characters.
pub fn bar(part: u64, total: u64, width: usize) -> String {
    if width == 0 || total == 0 || part == 0 {
        return String::new();
    }
    let eighths = ((part as u128 * width as u128 * 8) / total as u128).max(1) as usize;
    let full = eighths / 8;
    let rem = eighths % 8;
    let partial = ["", "▏", "▎", "▍", "▌", "▋", "▊", "▉"][rem];
    format!("{}{partial}", "█".repeat(full))
}

/// Picks a bar color by share of the total: big consumers stand out.
fn bar_color(pct: f64) -> &'static str {
    if pct >= 50.0 {
        RED
    } else if pct >= 20.0 {
        YELLOW
    } else {
        GREEN
    }
}

struct Ctx<'a> {
    opts: &'a TreeOptions,
    total: u64,
    out: String,
}

impl Ctx<'_> {
    fn row(&mut self, size: u64, label: &str, prefix: &str) {
        let pct = percent(size, self.total);
        let mut line = format!("{:>9} {:>5.1}%", human(size), pct);
        if self.opts.bar_width > 0 {
            let b = bar(size, self.total, self.opts.bar_width);
            let padded = format!("{b:<width$}", width = self.opts.bar_width);
            line.push(' ');
            line.push_str(&paint(
                &padded,
                bar_color(pct),
                self.opts.color && !b.is_empty(),
            ));
        }
        line.push_str("  ");
        line.push_str(&paint(prefix, DIM, self.opts.color));
        line.push_str(label);
        line.push('\n');
        self.out.push_str(&line);
    }

    fn label(&self, node: &Node) -> String {
        match node.kind {
            Kind::Dir => paint(&format!("{}/", node.name), BLUE_BOLD, self.opts.color),
            Kind::Symlink => paint(&format!("{}@", node.name), CYAN, self.opts.color),
            Kind::File => node.name.clone(),
        }
    }

    fn children(&mut self, node: &Node, prefix: &str, depth: usize) {
        if depth >= self.opts.depth {
            return;
        }
        let shown: Vec<&Node> = node
            .children
            .iter()
            .filter(|c| c.size >= self.opts.min_size)
            .take(self.opts.limit)
            .collect();
        let hidden = node.children.len() - shown.len();
        let hidden_size: u64 = node.children.iter().map(|c| c.size).sum::<u64>()
            - shown.iter().map(|c| c.size).sum::<u64>();

        for (i, child) in shown.iter().enumerate() {
            let last = i + 1 == shown.len() && hidden == 0;
            let branch = if last { "└── " } else { "├── " };
            let label = self.label(child);
            self.row(child.size, &label, &format!("{prefix}{branch}"));
            if child.is_dir() {
                let next = format!("{prefix}{}", if last { "    " } else { "│   " });
                self.children(child, &next, depth + 1);
            }
        }
        if hidden > 0 {
            let noun = if hidden == 1 { "entry" } else { "entries" };
            let label = paint(&format!("… {hidden} more {noun}"), DIM, self.opts.color);
            self.row(hidden_size, &label, &format!("{prefix}└── "));
        }
    }
}

/// Renders `root` as a size-sorted tree.
pub fn tree(root: &Node, root_label: &str, opts: &TreeOptions) -> String {
    let mut ctx = Ctx {
        opts,
        total: root.size,
        out: String::new(),
    };
    let label = if root.is_dir() {
        paint(root_label, BLUE_BOLD, opts.color)
    } else {
        root_label.to_string()
    };
    ctx.row(root.size, &label, "");
    ctx.children(root, "", 0);
    ctx.out
}

/// Renders a numbered list of the largest files with paths relative to `base`.
pub fn top_files(files: &[&Node], base: &Path, total: u64, color: bool) -> String {
    let mut out = String::new();
    let width = files.len().to_string().len();
    for (i, f) in files.iter().enumerate() {
        let rel = f.path.strip_prefix(base).unwrap_or(&f.path);
        let rel = rel.display().to_string().replace('\\', "/");
        let rel = if rel.is_empty() { f.name.clone() } else { rel };
        let _ = writeln!(
            out,
            "{:>width$}. {:>9} {:>5.1}%  {}",
            i + 1,
            human(f.size),
            percent(f.size, total),
            paint(&rel, if color { CYAN } else { "" }, color),
        );
    }
    out
}

/// Renders a size breakdown by file extension.
pub fn extensions(stats: &[ExtStat], total: u64, bar_width: usize, color: bool) -> String {
    let mut out = String::new();
    let ext_width = stats
        .iter()
        .map(|s| s.ext.chars().count())
        .max()
        .unwrap_or(0);
    for s in stats {
        let pct = percent(s.size, total);
        let mut line = format!("{:>9} {:>5.1}%", human(s.size), pct);
        if bar_width > 0 {
            let b = bar(s.size, total, bar_width);
            let padded = format!("{b:<bar_width$}");
            line.push(' ');
            line.push_str(&paint(&padded, bar_color(pct), color && !b.is_empty()));
        }
        let noun = if s.files == 1 { "file" } else { "files" };
        let _ = writeln!(
            out,
            "{line}  {:<ext_width$}  {}",
            s.ext,
            paint(&format!("{} {noun}", thousands(s.files)), DIM, color),
        );
    }
    out
}

/// A one-line summary of the scan.
pub fn summary(
    root: &Node,
    errors: u64,
    excluded: u64,
    hardlinks: u64,
    elapsed_ms: u128,
) -> String {
    let mut s = format!(
        "{} in {} {}, scanned in {} ms",
        human(root.size),
        thousands(root.files),
        if root.files == 1 { "file" } else { "files" },
        elapsed_ms
    );
    if hardlinks > 0 {
        let noun = if hardlinks == 1 {
            "hard link"
        } else {
            "hard links"
        };
        let _ = write!(s, ", {hardlinks} {noun} counted once");
    }
    if excluded > 0 {
        let _ = write!(s, ", {excluded} excluded");
    }
    if errors > 0 {
        let _ = write!(s, ", {errors} unreadable (permission denied or vanished)");
    }
    s
}

/// JSON document for `--json` output.
#[derive(Debug, Serialize)]
pub struct JsonReport {
    pub root: String,
    pub size: u64,
    pub size_human: String,
    pub files: u64,
    pub errors: u64,
    pub excluded: u64,
    /// Extra hard links whose size was not counted again (Unix).
    pub hardlinks: u64,
    pub tree: Node,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top: Option<Vec<JsonFile>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extensions: Option<Vec<ExtStat>>,
}

/// A file entry in the JSON `top` list.
#[derive(Debug, Serialize)]
pub struct JsonFile {
    pub path: String,
    pub size: u64,
}

/// Returns a copy of `node` limited to `depth` levels and `limit` children,
/// matching what the text tree shows.
pub fn prune(node: &Node, depth: usize, limit: usize, min_size: u64) -> Node {
    let mut copy = Node {
        children: Vec::new(),
        ..node.clone_shallow()
    };
    if depth > 0 {
        copy.children = node
            .children
            .iter()
            .filter(|c| c.size >= min_size)
            .take(limit)
            .map(|c| prune(c, depth - 1, limit, min_size))
            .collect();
    }
    copy
}

impl Node {
    /// Clones the node without its children.
    pub fn clone_shallow(&self) -> Node {
        Node {
            name: self.name.clone(),
            path: self.path.clone(),
            kind: self.kind,
            size: self.size,
            files: self.files,
            children: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn file(name: &str, size: u64) -> Node {
        Node {
            name: name.into(),
            path: PathBuf::from("root").join(name),
            kind: Kind::File,
            size,
            files: 1,
            children: vec![],
        }
    }

    fn dir(name: &str, mut children: Vec<Node>) -> Node {
        crate::scan::sort_children(&mut children);
        Node {
            name: name.into(),
            path: PathBuf::from(name),
            kind: Kind::Dir,
            size: children.iter().map(|c| c.size).sum(),
            files: children.iter().map(|c| c.files).sum(),
            children,
        }
    }

    fn sample() -> Node {
        dir(
            "root",
            vec![
                dir("src", vec![file("main.rs", 3000), file("lib.rs", 1000)]),
                file("big.bin", 6000),
                file("a.txt", 10),
                file("b.txt", 20),
            ],
        )
    }

    #[test]
    fn bars_scale() {
        assert_eq!(bar(10, 10, 4), "████");
        assert_eq!(bar(5, 10, 4), "██");
        assert_eq!(bar(1, 1000, 4), "▏");
        assert_eq!(bar(0, 10, 4), "");
        assert_eq!(bar(3, 0, 4), "");
        assert_eq!(bar(3, 8, 1), "▍");
    }

    #[test]
    fn percent_handles_zero() {
        assert_eq!(percent(1, 0), 0.0);
        assert_eq!(percent(1, 4), 25.0);
    }

    #[test]
    fn renders_tree_with_branches() {
        let out = tree(&sample(), "root", &TreeOptions::default());
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 7, "{out}");
        assert!(lines[0].ends_with("  root"), "{}", lines[0]);
        assert!(lines[0].contains("100.0%"));
        assert!(lines[1].ends_with("├── big.bin"), "{}", lines[1]);
        assert!(lines[2].ends_with("├── src/"), "{}", lines[2]);
        assert!(lines[3].ends_with("│   ├── main.rs"), "{}", lines[3]);
        assert!(lines[4].ends_with("│   └── lib.rs"), "{}", lines[4]);
        assert!(lines[6].ends_with("└── a.txt"), "{}", lines[6]);
        assert!(!out.contains('\x1b'));
    }

    #[test]
    fn folds_entries_beyond_limit_and_min_size() {
        let opts = TreeOptions {
            limit: 2,
            depth: 1,
            ..TreeOptions::default()
        };
        let out = tree(&sample(), "root", &opts);
        assert!(out.contains("└── … 2 more entries"), "{out}");
        assert!(
            out.contains("30 B"),
            "folded size should be 10+20 bytes: {out}"
        );

        let opts = TreeOptions {
            min_size: 100,
            depth: 1,
            ..TreeOptions::default()
        };
        let out = tree(&sample(), "root", &opts);
        assert!(out.contains("… 2 more entries"), "{out}");
        assert!(!out.contains("a.txt"));
    }

    #[test]
    fn depth_zero_shows_root_only() {
        let opts = TreeOptions {
            depth: 0,
            ..TreeOptions::default()
        };
        assert_eq!(tree(&sample(), "root", &opts).lines().count(), 1);
    }

    #[test]
    fn color_and_no_bars() {
        let opts = TreeOptions {
            color: true,
            bar_width: 0,
            ..TreeOptions::default()
        };
        let out = tree(&sample(), "root", &opts);
        assert!(out.contains("\x1b[1;34msrc/\x1b[0m"));
        assert!(!out.contains('█'));
    }

    #[test]
    fn top_files_lists_relative_paths() {
        let root = sample();
        let files = crate::scan::largest_files(&root, 2);
        let out = top_files(&files, std::path::Path::new("root"), root.size, false);
        assert_eq!(
            out,
            "1.   5.9 KiB  59.8%  big.bin\n2.   2.9 KiB  29.9%  main.rs\n"
        );
    }

    #[test]
    fn prune_limits_depth_and_children() {
        let pruned = prune(&sample(), 1, 2, 0);
        assert_eq!(pruned.children.len(), 2);
        assert!(pruned.children.iter().all(|c| c.children.is_empty()));
        assert_eq!(pruned.size, sample().size);
    }

    #[test]
    fn summary_mentions_errors() {
        let s = summary(&sample(), 2, 1, 3, 5);
        assert!(s.contains("3 hard links counted once"), "{s}");
        assert!(s.contains("9.8 KiB in 5 files"), "{s}");
        assert!(s.contains("1 excluded"));
        assert!(s.contains("2 unreadable"));
        let one = summary(&sample(), 0, 0, 1, 5);
        assert!(one.contains(", 1 hard link counted once"), "{one}");
    }
}
