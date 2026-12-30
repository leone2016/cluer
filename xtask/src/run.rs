//! Ejecución de comandos de cargo.

use std::process::Command;

use crate::{
    limits::{COVERAGE_IGNORE, GTK_CRATES, MIN_COVERAGE},
    version::{self, Version},
};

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

/// La versión del build: la de `CLUER_VERSION` (el workflow de release la saca del tag) o la de ahora.
fn build_version() -> Result<Version, String> {
    match std::env::var("CLUER_VERSION") {
        Ok(tag) if !tag.is_empty() => Version::parse(&tag),
        _ => Ok(version::now()),
    }
}

/// Build `--release` con la versión dentro del binario y, en macOS, el `.app` y el `.dmg`.
/// 🐧 `AppImage` y 🪟 instalador: `packaging/linux` y `packaging/windows` (los llama el workflow).
pub(crate) fn package() -> Result<(), String> {
    let v = build_version()?;
    println!("→ versión {}", v.tag());
    let status = Command::new(env!("CARGO"))
        .args(["build", "--release", "--package", "cluer"])
        .env("CLUER_VERSION", v.tag())
        .status()
        .map_err(|e| format!("no se pudo ejecutar cargo: {e}"))?;
    if !status.success() {
        return Err(format!("`cargo build --release` falló ({status})"));
    }
    #[cfg(target_os = "macos")]
    {
        let root = std::env::current_dir().map_err(|e| e.to_string())?;
        crate::bundle_macos::bundle(&root, &v)?;
    }
    Ok(())
}

/// Crea (sin subirlo) el tag de la versión de ahora.
pub(crate) fn tag(v: &Version) -> Result<(), String> {
    let tag = v.tag();
    let status = Command::new("git")
        .args(["tag", "-a", &tag, "-m", &format!("Cluer {tag}")])
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("git tag falló".into());
    }
    println!("→ tag {tag} creado. Para publicar el release:\n  git push origin main {tag}");
    Ok(())
}

pub(crate) fn install_hooks() -> Result<(), String> {
    let status = Command::new("git")
        .args(["config", "core.hooksPath", ".githooks"])
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err("git config falló (¿repositorio git inicializado?)".into()) }
}
