//! Regla: ningún archivo `.rs` supera `MAX_FILE_LINES` líneas.

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::limits::MAX_FILE_LINES;

const ROOTS: &[&str] = &["crates", "apps", "xtask"];

pub(crate) fn check() -> Result<(), String> {
    let mut files = vec![];
    for root in ROOTS {
        collect(Path::new(root), &mut files);
    }
    let offenders = oversized(&files, MAX_FILE_LINES);
    println!("→ size: {} archivos revisados (máx. {MAX_FILE_LINES} líneas)", files.len());
    if offenders.is_empty() {
        return Ok(());
    }
    let list: Vec<String> =
        offenders.iter().map(|(p, n)| format!("  {} ({n} líneas)", p.display())).collect();
    Err(format!("archivos demasiado largos, divídelos en módulos:\n{}", list.join("\n")))
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "target") {
                collect(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn oversized(files: &[PathBuf], max: usize) -> Vec<(PathBuf, usize)> {
    files
        .iter()
        .filter_map(|p| {
            let n = fs::read_to_string(p).ok()?.lines().count();
            (n > max).then(|| (p.clone(), n))
        })
        .collect()
}
