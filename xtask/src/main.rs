//! `cargo xtask <comando>`: puertas de calidad de Cluer.
//!
//! | Comando     | Qué hace |
//! |-------------|----------|
//! | `fmt`       | `cargo fmt --check` |
//! | `lint`      | `cargo clippy --all-targets -- -D warnings` (reglas en Cargo.toml + clippy.toml) |
//! | `size`      | Ningún `.rs` supera [`limits::MAX_FILE_LINES`] líneas |
//! | `arch`      | Las dependencias entre crates respetan la arquitectura limpia |
//! | `test`      | Tests unitarios |
//! | `coverage`  | Tests con cobertura ≥ [`limits::MIN_COVERAGE`] % de líneas |
//! | `ci`        | Todo lo anterior en orden (lo que corre en CI y en `pre-push`) |
//! | `quick`     | fmt + lint + size + arch (lo que corre en `pre-commit`) |
//! | `package`   | `ci` y, si pasa, build `--release` y bundle (🍎 `target/dist/Cluer.app` + `.dmg`) |
//! | `bundle`    | Build `--release` y bundle sin `ci` (lo usa el workflow de release, que ya pasó `ci`) |
//! | `version`   | Sin argumento: el tag de ahora (`vcluler-AAAA-MM-DD-HH.MM.SS`, UTC). Con un tag: lo comprueba e imprime sus formas (`CLAVE=valor`) |
//! | `tag`       | Crea el tag de git de ahora (no lo sube) |
//! | `hooks`     | Instala los git hooks de `.githooks/` |
#![allow(clippy::print_stdout, clippy::print_stderr)]

mod arch;
#[cfg(target_os = "macos")]
mod bundle_macos;
mod limits;
mod run;
mod size;
mod version;

use std::process::ExitCode;

fn main() -> ExitCode {
    let cmd = std::env::args().nth(1).unwrap_or_else(|| "help".into());
    let result = match cmd.as_str() {
        "fmt" => run::fmt(),
        "lint" => run::lint(),
        "size" => size::check(),
        "arch" => arch::check(),
        "test" => run::test(),
        "coverage" => run::coverage(),
        "quick" => quick(),
        "ci" => ci(),
        "package" => ci().and_then(|()| run::package()),
        "bundle" => run::package(),
        "version" => print_version(std::env::args().nth(2).as_deref()),
        "tag" => run::tag(&version::now()),
        "hooks" => run::install_hooks(),
        _ => {
            println!(
                "uso: cargo xtask <fmt|lint|size|arch|test|coverage|quick|ci|package|bundle|version|tag|hooks>"
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => {
            println!("✔ xtask {cmd}: OK");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("✘ xtask {cmd}: {e}");
            ExitCode::FAILURE
        }
    }
}

fn print_version(tag: Option<&str>) -> Result<(), String> {
    match tag {
        None => println!("{}", version::now().tag()),
        Some(t) => print!("{}", version::Version::parse(t)?.env_lines()),
    }
    Ok(())
}

fn quick() -> Result<(), String> {
    run::fmt()?;
    run::lint()?;
    size::check()?;
    arch::check()
}

fn ci() -> Result<(), String> {
    quick()?;
    run::coverage()
}
