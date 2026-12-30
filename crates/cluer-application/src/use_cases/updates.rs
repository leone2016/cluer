//! ¿Hay una versión nueva de Cluer? Compara el tag del build con el del último release publicado
//! y elige el instalador de este sistema.
//!
//! Las versiones son fechas (`vcluer-AAAA-MM-DD-HH.MM.SS`, UTC), así que «más nueva» = fecha
//! posterior. Un build de desarrollo (`1.0.0-dev`) no tiene fecha: nunca ofrece actualizar.

use cluer_domain::ports::{Release, ReleaseAsset};

const PREFIX: &str = "vcluer-";

/// Cada cuánto se vuelve a mirar (además de al arrancar).
pub const CHECK_EVERY: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);

/// Fecha y hora de un tag de versión, en un orden que se puede comparar.
pub fn stamp(tag: &str) -> Option<[u32; 6]> {
    let rest = tag.strip_prefix(PREFIX)?;
    let parts: Vec<u32> = rest.split(['-', '.']).map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let lens: Vec<usize> = rest.split(['-', '.']).map(str::len).collect();
    (lens == [4, 2, 2, 2, 2, 2]).then(|| parts.try_into().ok()).flatten()
}

/// `true` si `latest` es posterior a `current`. Sin fecha en alguno de los dos, nunca.
pub fn is_newer(current: &str, latest: &str) -> bool {
    matches!((stamp(current), stamp(latest)), (Some(c), Some(l)) if l > c)
}

/// La versión para la gente: `vcluer-2026-12-30-20.02.11` → `2026-12-30 20:02`.
pub fn label(tag: &str) -> String {
    stamp(tag).map_or_else(
        || tag.to_owned(),
        |[y, mo, d, h, mi, _]| format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}"),
    )
}

/// Final del nombre del instalador de este sistema (ver `.github/workflows/release.yml`).
pub fn asset_suffix(os: &str, arch: &str) -> Option<String> {
    let arch = match (os, arch) {
        ("macos", "aarch64") => "arm64",
        ("windows", "x86_64") => "x64",
        (_, a) => a,
    };
    match os {
        "macos" => Some(format!("-macos-{arch}.dmg")),
        "windows" => Some(format!("-windows-{arch}-setup.exe")),
        "linux" => Some(format!("-linux-{arch}.AppImage")),
        _ => None,
    }
}

/// Una actualización disponible: qué mostrar y qué abrir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub tag: String,
    /// Texto del botón.
    pub button: String,
    /// El instalador de este sistema o, si no hay, la página del release.
    pub url: String,
}

/// La actualización que ofrecer, si el release es más nuevo que este build.
pub fn available(current: &str, release: &Release, os: &str, arch: &str) -> Option<Update> {
    if !is_newer(current, &release.tag) {
        return None;
    }
    let installer: Option<&ReleaseAsset> =
        asset_suffix(os, arch).and_then(|end| release.assets.iter().find(|a| a.name.ends_with(&end)));
    Some(Update {
        tag: release.tag.clone(),
        button: format!("⬆ Actualizar a {}", label(&release.tag)),
        url: installer.map_or_else(|| release.page.clone(), |a| a.url.clone()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, names: &[&str]) -> Release {
        Release {
            tag: tag.into(),
            page: format!("https://github.com/x/cluer/releases/tag/{tag}"),
            assets: names
                .iter()
                .map(|n| ReleaseAsset { name: (*n).into(), url: format!("https://dl/{n}") })
                .collect(),
        }
    }

    #[test]
    fn versions_compare_by_date() {
        let old = "vcluer-2026-12-30-08.30.05";
        assert!(is_newer(old, "vcluer-2026-12-30-08.30.06"));
        assert!(is_newer(old, "vcluer-2027-01-01-00.00.00"));
        assert!(!is_newer(old, old));
        assert!(!is_newer("vcluer-2027-01-01-00.00.00", old));
        assert!(!is_newer("1.0.0-dev", "vcluer-2027-01-01-00.00.00"), "en desarrollo nunca");
        assert!(!is_newer(old, "v1.0.0"));
        assert_eq!(stamp("vcluer-2026-12-30-08.30"), None);
        assert_eq!(stamp("vcluer-2026-12-30-08.30.5"), None);
        assert_eq!(stamp("vcluer-2026-12-30-08.30.xx"), None);
        assert_eq!(stamp(old), Some([2026, 12, 30, 8, 30, 5]));
        assert_eq!(label(old), "2026-12-30 08:30");
        assert_eq!(label("otro"), "otro");
    }

    #[test]
    fn each_system_gets_its_installer() {
        assert_eq!(asset_suffix("macos", "aarch64").unwrap(), "-macos-arm64.dmg");
        assert_eq!(asset_suffix("windows", "x86_64").unwrap(), "-windows-x64-setup.exe");
        assert_eq!(asset_suffix("linux", "x86_64").unwrap(), "-linux-x86_64.AppImage");
        assert_eq!(asset_suffix("freebsd", "x86_64"), None);
        let files = [
            "cluer-2027-01-01-00.00.00-macos-arm64.dmg",
            "cluer-2027-01-01-00.00.00-windows-x64-setup.exe",
            "cluer-2027-01-01-00.00.00-linux-x86_64.AppImage",
            "SHA256SUMS",
        ];
        let r = release("vcluer-2027-01-01-00.00.00", &files);
        let u = available("vcluer-2026-12-30-08.30.05", &r, "windows", "x86_64").unwrap();
        assert_eq!(u.url, "https://dl/cluer-2027-01-01-00.00.00-windows-x64-setup.exe");
        assert_eq!(u.button, "⬆ Actualizar a 2027-01-01 00:00");
        assert_eq!(u.tag, r.tag);
        let mac = available("vcluer-2026-12-30-08.30.05", &r, "macos", "aarch64").unwrap();
        assert!(mac.url.ends_with("macos-arm64.dmg"));
        let intel = available("vcluer-2026-12-30-08.30.05", &r, "macos", "x86_64").unwrap();
        assert_eq!(intel.url, r.page, "sin instalador para este sistema: la página del release");
        assert_eq!(available("vcluer-2027-01-01-00.00.00", &r, "linux", "x86_64"), None, "ya al día");
        assert_eq!(available("1.0.0-dev", &r, "linux", "x86_64"), None);
        assert!(CHECK_EVERY.as_secs() >= 3600);
    }
}
