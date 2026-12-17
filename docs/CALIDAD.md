# Cluer: calidad de código

El equivalente en Rust a `tslint`/`eslint` + `prettier` + `jest --coverage` + `husky`:

| TypeScript | Cluer (Rust) |
|---|---|
| tslint / eslint + `.eslintrc` | **clippy** + `[workspace.lints]` en `Cargo.toml` + `clippy.toml` |
| prettier | **rustfmt** + `rustfmt.toml` |
| `max-lines` / `max-lines-per-function` | `cargo xtask size` (archivo ≤ 800) + `clippy::too_many_lines` (función ≤ 200) |
| eslint-plugin-boundaries / dependency-cruiser | `cargo xtask arch` |
| jest --coverage + `coverageThreshold` | **cargo-llvm-cov** con `--fail-under-lines 90` (`cargo xtask coverage`) |
| husky (pre-commit / pre-push) | `.githooks/` + `cargo xtask hooks` |
| npm scripts | `cargo xtask <comando>` (Rust puro: funciona igual en macOS, Windows y Linux) |

## Cuándo se ejecuta cada cosa

| Momento | Qué corre | Si falla |
|---|---|---|
| Al guardar (editor) | rust-analyzer con clippy | aviso en el editor |
| `git commit` | `cargo xtask quick` (fmt, lint, size, arch) | se cancela el commit |
| `git push` | `cargo xtask ci` (quick + tests + cobertura ≥ 90 %) | se cancela el push |
| Pull request / push a `main` | GitHub Actions: `quick` + `test` en macOS, Windows y Ubuntu, más `coverage` | PR en rojo |
| **Empaquetado** | `cargo xtask package` = `ci` y después `cargo build --release` | no se genera el build |
| Cuando quieras | `cargo xtask ci` | — |

> **¿Por qué no se corren los tests en cada `cargo build`?** Un `build.rs` que lance tests haría recursión con cargo, multiplicaría el tiempo de cada compilación incremental y no puede fallar con mensajes claros. La práctica estándar en Rust es exigir la puerta en los puntos de entrega: commit, push, CI y **empaquetado**. `cargo xtask package` es el único camino soportado para crear builds distribuibles.

## Reglas de lint y por qué

| Regla | Nivel | Motivo |
|---|---|---|
| `clippy::all` | deny | Errores reales y código no idiomático |
| `clippy::pedantic` | warn (→ error en CI) | Calidad alta: casts con pérdida, docs, closures redundantes… |
| `too_many_lines` (200) | deny | Funciones legibles y testeables |
| `cognitive_complexity` (25) | warn | Evita funciones con demasiadas ramas |
| `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented` | deny | Una app de escritorio no debe cerrarse en caliente; los errores se propagan con `AdapterError` |
| `indexing_slicing` | warn | `v[i]` puede hacer panic; usa `.get()` |
| `undocumented_unsafe_blocks` | deny | Hay FFI con AppKit/Win32/X11: cada `unsafe` debe justificarse |
| `print_stdout`, `print_stderr`, `dbg_macro` | deny | Se usa `tracing` |
| `unsafe_op_in_unsafe_fn` | deny | `unsafe` explícito incluso dentro de `unsafe fn` |
| `unreachable_pub` | warn | Visibilidad mínima: `pub(crate)` dentro de módulos privados |
| `missing_debug_implementations` | warn | Todo tipo público se puede inspeccionar en logs |
| `module_name_repetitions`, `missing_errors_doc`, `missing_panics_doc`, `must_use_candidate` | allow | Ruido sin valor en este proyecto |

En tests se permiten `unwrap`/`expect`/`panic`/indexado (`clippy.toml`).

## Cobertura

- Herramienta: `cargo-llvm-cov` (instrumentación LLVM, precisa por línea).
- Umbral: **90 % de líneas** sobre el código testeable.
- Excluido (y sólo esto): `xtask/`, `cluer-ui/`, `apps/cluer/` y los archivos de *glue* de plataforma `cluer-{cloak,audio,screen}/src/{macos,windows,linux}*`. Esos archivos sólo hacen llamadas FFI o lanzan procesos y se validan con las checklists manuales del roadmap. **Toda la lógica vive fuera de ellos.**
- Informe HTML local: `cargo llvm-cov --workspace --exclude cluer-ui --exclude cluer --html --open`

Estado al crear esta guía: **98,5 %** (725 líneas, 11 sin cubrir).

## Instalación de herramientas (una vez)
```bash
rustup component add rustfmt clippy llvm-tools-preview
cargo install cargo-llvm-cov      # o: brew install cargo-llvm-cov
cargo xtask hooks                 # activa pre-commit / pre-push
```

## Mejoras opcionales futuras
- `cargo-deny`: licencias y vulnerabilidades de dependencias (importante al empaquetar sox/audiotee).
- `cargo-machete`: dependencias no usadas.
- `cargo-mutants`: pruebas de mutación para comprobar que los tests detectan fallos de verdad.
