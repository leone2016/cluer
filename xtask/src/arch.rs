//! Regla: las dependencias internas respetan la arquitectura limpia.
//! Se lee `cargo metadata` y se compara contra la tabla `ALLOWED`.

use std::process::Command;

use serde_json::Value;

/// crate → crates internos de los que PUEDE depender.
const ALLOWED: &[(&str, &[&str])] = &[
    ("cluer-domain", &[]),
    ("cluer-application", &["cluer-domain"]),
    ("cluer-cloak", &["cluer-domain"]),
    ("cluer-audio", &["cluer-domain"]),
    ("cluer-screen", &["cluer-domain"]),
    ("cluer-stt", &["cluer-domain"]),
    ("cluer-llm", &["cluer-domain"]),
    ("cluer-storage", &["cluer-domain"]),
    ("cluer-secrets", &["cluer-domain"]),
    ("cluer-hotkeys", &["cluer-domain"]),
    ("cluer-permissions", &["cluer-domain"]),
    ("cluer-updates", &["cluer-domain"]),
    (
        "cluer-cli",
        &[
            "cluer-domain",
            "cluer-application",
            "cluer-stt",
            "cluer-secrets",
            "cluer-audio",
            "cluer-llm",
            "cluer-screen",
            "cluer-permissions",
        ],
    ),
    ("cluer-ui", &["cluer-domain", "cluer-application"]),
    (
        "cluer",
        &[
            "cluer-domain",
            "cluer-application",
            "cluer-cloak",
            "cluer-audio",
            "cluer-screen",
            "cluer-stt",
            "cluer-llm",
            "cluer-storage",
            "cluer-secrets",
            "cluer-hotkeys",
            "cluer-permissions",
            "cluer-updates",
            "cluer-ui",
        ],
    ),
    ("xtask", &[]),
];

pub(crate) fn check() -> Result<(), String> {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .output()
        .map_err(|e| e.to_string())?;
    let meta: Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let packages = meta.get("packages").and_then(Value::as_array).ok_or("metadata sin packages")?;
    let mut errors = vec![];
    for pkg in packages {
        errors.extend(violations(pkg));
    }
    println!("→ arch: {} crates revisados", packages.len());
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!("violaciones de arquitectura:\n{}", errors.join("\n")))
    }
}

fn violations(pkg: &Value) -> Vec<String> {
    let name = pkg.get("name").and_then(Value::as_str).unwrap_or_default();
    let Some((_, allowed)) = ALLOWED.iter().find(|(n, _)| *n == name) else {
        return vec![format!("  {name}: crate nuevo, añádelo a ALLOWED en xtask/src/arch.rs")];
    };
    pkg.get("dependencies")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|d| d.get("name").and_then(Value::as_str))
        .filter(|d| (d.starts_with("cluer") || *d == "xtask") && !allowed.contains(d))
        .map(|d| format!("  {name} → {d} NO permitido"))
        .collect()
}
