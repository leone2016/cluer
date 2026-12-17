//! Límites del proyecto. Cambiarlos aquí = cambiarlos para todos (humanos y agentes).
//! El límite de líneas por función vive en `clippy.toml` (`too-many-lines-threshold = 200`).

/// Máximo de líneas por archivo `.rs`.
pub(crate) const MAX_FILE_LINES: usize = 800;

/// Cobertura mínima de líneas exigida.
pub(crate) const MIN_COVERAGE: u8 = 90;

/// Archivos excluidos de la cobertura: *glue* con el sistema operativo o la UI, que
/// sólo puede verificarse con pruebas manuales/integración en cada plataforma
/// (checklists de docs/ROADMAP.md). Toda lógica testeable debe vivir FUERA de estos archivos.
pub(crate) const COVERAGE_IGNORE: &str = concat!(
    r"xtask/",
    r"|crates/cluer-ui/",
    r"|apps/cluer/",
    r"|crates/cluer-(cloak|audio|screen)/src/(macos|windows|linux)(\.rs|/)",
);

/// Crates que necesitan GTK y quedan fuera de tests/coverage hasta que GTK esté en CI.
pub(crate) const GTK_CRATES: &[&str] = &["cluer-ui", "cluer"];
