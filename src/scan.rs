//! Parallel directory scanning.
//!
//! The walk recurses into sub-directories with rayon so independent subtrees
//! are measured on different threads. Symlinks are never followed, which
//! avoids cycles and double counting of linked trees.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use globset::GlobSet;
use rayon::prelude::*;
use serde::Serialize;

/// The kind of a scanned entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    File,
    Dir,
    Symlink,
}

/// One file or directory with its total (apparent) size.
#[derive(Debug, Clone, Serialize)]
pub struct Node {
    pub name: String,
    #[serde(skip)]
    pub path: PathBuf,
    pub kind: Kind,
    /// Size in bytes; for directories the sum of everything below.
    pub size: u64,
    /// Number of files below (1 for a file).
    pub files: u64,
    /// Children, sorted largest first. Empty for files.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
}

impl Node {
    pub fn is_dir(&self) -> bool {
        self.kind == Kind::Dir
    }
}

/// Options controlling a scan.
#[derive(Debug, Default)]
pub struct ScanOptions {
    /// Entries whose name or path relative to the root matches are skipped.
    pub exclude: Option<GlobSet>,
    /// Skip entries whose name starts with a dot.
    pub skip_hidden: bool,
}

/// Counters collected while scanning.
#[derive(Debug, Default)]
pub struct ScanStats {
    pub errors: AtomicU64,
    pub excluded: AtomicU64,
    /// Extra hard links to already-counted files (Unix only); their size is not counted again.
    pub hardlinks: AtomicU64,
    seen_inodes: std::sync::Mutex<std::collections::HashSet<(u64, u64)>>,
}

impl ScanStats {
    /// Returns true if this (device, inode) pair was already counted.
    #[cfg_attr(not(unix), allow(dead_code))]
    fn already_seen(&self, dev: u64, ino: u64) -> bool {
        let mut seen = self.seen_inodes.lock().unwrap_or_else(|e| e.into_inner());
        !seen.insert((dev, ino))
    }
}

/// Counts a hard-linked file only once: later links get size 0.
#[cfg(unix)]
fn dedupe_hardlink(mut node: Node, meta: &fs::Metadata, stats: &ScanStats) -> Node {
    use std::os::unix::fs::MetadataExt;
    if node.kind == Kind::File && meta.nlink() > 1 && stats.already_seen(meta.dev(), meta.ino()) {
        node.size = 0;
        stats.hardlinks.fetch_add(1, Ordering::Relaxed);
    }
    node
}

#[cfg(not(unix))]
fn dedupe_hardlink(node: Node, _meta: &fs::Metadata, _stats: &ScanStats) -> Node {
    node
}

/// Errors that stop a scan before it starts.
#[derive(Debug)]
pub enum ScanError {
    NotFound(PathBuf),
    Io(PathBuf, std::io::Error),
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScanError::NotFound(p) => write!(f, "{}: no such file or directory", p.display()),
            ScanError::Io(p, e) => write!(f, "{}: {e}", p.display()),
        }
    }
}

impl std::error::Error for ScanError {}

/// Scans `root` and returns its tree plus scan statistics.
pub fn scan(root: &Path, opts: &ScanOptions) -> Result<(Node, ScanStats), ScanError> {
    let meta = fs::symlink_metadata(root).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            ScanError::NotFound(root.to_path_buf())
        } else {
            ScanError::Io(root.to_path_buf(), e)
        }
    })?;
    let stats = ScanStats::default();
    let name = display_name(root);
    let node = if meta.is_dir() {
        scan_dir(root, name, root, opts, &stats)
    } else {
        leaf(root.to_path_buf(), name, &meta)
    };
    Ok((node, stats))
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn leaf(path: PathBuf, name: String, meta: &fs::Metadata) -> Node {
    let kind = if meta.file_type().is_symlink() {
        Kind::Symlink
    } else {
        Kind::File
    };
    Node {
        name,
        path,
        kind,
        size: if kind == Kind::Symlink { 0 } else { meta.len() },
        files: 1,
        children: Vec::new(),
    }
}

fn is_excluded(path: &Path, name: &str, root: &Path, opts: &ScanOptions) -> bool {
    if opts.skip_hidden && name.starts_with('.') {
        return true;
    }
    let Some(set) = &opts.exclude else {
        return false;
    };
    if set.is_match(name) {
        return true;
    }
    path.strip_prefix(root)
        .map(|rel| set.is_match(rel))
        .unwrap_or(false)
}

fn scan_dir(dir: &Path, name: String, root: &Path, opts: &ScanOptions, stats: &ScanStats) -> Node {
    let entries: Vec<(PathBuf, String)> = match fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|entry| match entry {
                Ok(e) => Some((e.path(), e.file_name().to_string_lossy().into_owned())),
                Err(_) => {
                    stats.errors.fetch_add(1, Ordering::Relaxed);
                    None
                }
            })
            .collect(),
        Err(_) => {
            stats.errors.fetch_add(1, Ordering::Relaxed);
            Vec::new()
        }
    };

    let mut children: Vec<Node> = entries
        .into_par_iter()
        .filter_map(|(path, child_name)| {
            if is_excluded(&path, &child_name, root, opts) {
                stats.excluded.fetch_add(1, Ordering::Relaxed);
                return None;
            }
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_dir() => Some(scan_dir(&path, child_name, root, opts, stats)),
                Ok(meta) => Some(dedupe_hardlink(leaf(path, child_name, &meta), &meta, stats)),
                Err(_) => {
                    stats.errors.fetch_add(1, Ordering::Relaxed);
                    None
                }
            }
        })
        .collect();

    sort_children(&mut children);
    let size = children.iter().map(|c| c.size).sum();
    let files = children.iter().map(|c| c.files).sum();
    Node {
        name,
        path: dir.to_path_buf(),
        kind: Kind::Dir,
        size,
        files,
        children,
    }
}

/// Sorts largest first, then by name for a stable order.
pub fn sort_children(children: &mut [Node]) {
    children.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
}

/// Returns the `n` largest files anywhere in the tree, largest first.
pub fn largest_files(root: &Node, n: usize) -> Vec<&Node> {
    let mut files = Vec::new();
    collect_files(root, &mut files);
    files.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    files.truncate(n);
    files
}

fn collect_files<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    if node.is_dir() {
        for child in &node.children {
            collect_files(child, out);
        }
    } else {
        out.push(node);
    }
}

/// Orderings for directory children.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    /// Largest first (the default).
    #[default]
    Size,
    /// Alphabetical, case-insensitive.
    Name,
    /// Most files first.
    Files,
}

/// Re-sorts every directory in the tree by `key`.
pub fn sort_tree(node: &mut Node, key: SortKey) {
    match key {
        SortKey::Size => sort_children(&mut node.children),
        SortKey::Name => node.children.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.name.cmp(&b.name))
        }),
        SortKey::Files => node.children.sort_by(|a, b| {
            b.files
                .cmp(&a.files)
                .then_with(|| b.size.cmp(&a.size))
                .then_with(|| a.name.cmp(&b.name))
        }),
    }
    for child in &mut node.children {
        sort_tree(child, key);
    }
}

/// Total size and count of files sharing an extension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExtStat {
    /// Lower-cased extension with a leading dot, or `(none)`.
    pub ext: String,
    pub size: u64,
    pub files: u64,
}

/// Aggregates file sizes by extension, largest total first.
pub fn by_extension(root: &Node) -> Vec<ExtStat> {
    let mut files = Vec::new();
    collect_files(root, &mut files);
    let mut map: std::collections::HashMap<String, (u64, u64)> = std::collections::HashMap::new();
    for f in files {
        let ext = Path::new(&f.name)
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
            .unwrap_or_else(|| "(none)".to_string());
        let entry = map.entry(ext).or_default();
        entry.0 += f.size;
        entry.1 += 1;
    }
    let mut out: Vec<ExtStat> = map
        .into_iter()
        .map(|(ext, (size, files))| ExtStat { ext, size, files })
        .collect();
    out.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.ext.cmp(&b.ext)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, size: u64) -> Node {
        Node {
            name: name.into(),
            path: PathBuf::from(name),
            kind: Kind::File,
            size,
            files: 1,
            children: vec![],
        }
    }

    fn dir(name: &str, children: Vec<Node>) -> Node {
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
                file("b.LOG", 50),
                dir(
                    "Assets",
                    vec![file("x.png", 10), file("y.png", 15), file("z", 1)],
                ),
                file("a.log", 70),
                file("Makefile", 5),
            ],
        )
    }

    #[test]
    fn groups_by_extension_case_insensitively() {
        let stats = by_extension(&sample());
        let got: Vec<(&str, u64, u64)> = stats
            .iter()
            .map(|s| (s.ext.as_str(), s.size, s.files))
            .collect();
        assert_eq!(
            got,
            vec![(".log", 120, 2), (".png", 25, 2), ("(none)", 6, 2)]
        );
    }

    #[test]
    fn sorts_tree_by_each_key() {
        let names = |n: &Node| {
            n.children
                .iter()
                .map(|c| c.name.clone())
                .collect::<Vec<_>>()
        };
        let mut root = sample();

        sort_tree(&mut root, SortKey::Size);
        assert_eq!(names(&root), ["a.log", "b.LOG", "Assets", "Makefile"]);

        sort_tree(&mut root, SortKey::Name);
        assert_eq!(names(&root), ["a.log", "Assets", "b.LOG", "Makefile"]);
        assert_eq!(names(&root.children[1]), ["x.png", "y.png", "z"]);

        sort_tree(&mut root, SortKey::Files);
        assert_eq!(names(&root), ["Assets", "a.log", "b.LOG", "Makefile"]);
    }

    #[test]
    fn largest_files_across_levels() {
        let root = sample();
        let top: Vec<&str> = largest_files(&root, 3)
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(top, ["a.log", "b.LOG", "y.png"]);
    }
}
