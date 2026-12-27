//! Ejecución de comandos de cargo.

use std::process::Command;

use crate::limits::{COVERAGE_IGNORE, GTK_CRATES, MIN_COVERAGE};

fn cargo(args: &[&str]) -> Result<(), String> {
    println!("→ cargo {}", args.join(" "));
    let status = Command::new(env!("CARGO"))
        .args(args)
        .status()
        .map_err(|e| format!("no se pudo ejecutar cargo: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("`cargo {}` falló ({status})", args.join(" "))) }
}

/// `--workspace --exclude <gtk>` salvo que `CLUER_WITH_GTK=1`.
fn scope() -> Vec<&'static str> {
    let mut v = vec!["--workspace"];
    if std::env::var("CLUER_WITH_GTK").as_deref() != Ok("1") {
        for c in GTK_CRATES {
            v.extend(["--exclude", c]);
        }
    }
    v
}

fn with_scope<'a>(base: &[&'a str], tail: &[&'a str]) -> Vec<&'a str> {
    let mut v: Vec<&str> = base.to_vec();
    v.extend(scope());
    v.extend(tail);
    v
}

pub(crate) fn fmt() -> Result<(), String> {
    cargo(&["fmt", "--all", "--check"]).map_err(|e| format!("{e}\n  arreglo: `cargo fmt --all`"))
}

pub(crate) fn lint() -> Result<(), String> {
    cargo(&with_scope(&["clippy", "--all-targets"], &["--", "-D", "warnings"]))
}

pub(crate) fn test() -> Result<(), String> {
    cargo(&with_scope(&["test"], &[]))
}

pub(crate) fn coverage() -> Result<(), String> {
    let min = MIN_COVERAGE.to_string();
    cargo(&with_scope(
        &["llvm-cov"],
        &["--ignore-filename-regex", COVERAGE_IGNORE, "--fail-under-lines", &min, "--summary-only"],
    ))
    .map_err(|e| {
        format!(
            "{e}\n  cobertura < {MIN_COVERAGE}% o cargo-llvm-cov no instalado \
             (`cargo install cargo-llvm-cov` + `rustup component add llvm-tools-preview`)"
        )
    })
}

pub(crate) fn package() -> Result<(), String> {
    cargo(&["build", "--release", "--package", "cluer"])?;
    // Bundle por plataforma: 🍎 .app/.dmg. 🪟 .msi y 🐧 Flatpak/AppImage, pendientes.
    #[cfg(target_os = "macos")]
    {
        let root = std::env::current_dir().map_err(|e| e.to_string())?;
        crate::bundle_macos::bundle(&root)?;
    }
    Ok(())
}

pub(crate) fn install_hooks() -> Result<(), String> {
    let status = Command::new("git")
        .args(["config", "core.hooksPath", ".githooks"])
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err("git config falló (¿repositorio git inicializado?)".into()) }
}
