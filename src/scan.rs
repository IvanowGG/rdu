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
                Ok(meta) => Some(leaf(path, child_name, &meta)),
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
