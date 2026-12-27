//! Arranque desde `Cluer.app` (macOS): GTK viene dentro del bundle, no de Homebrew, así que hay
//! que decirle dónde están sus recursos **antes** de iniciarlo (variables de entorno).
//!
//! `cargo xtask package` deja en `Contents/Resources`:
//! - `share/glib-2.0/schemas/gschemas.compiled` (ajustes de GTK),
//! - `lib/gdk-pixbuf-2.0/2.10.0/loaders/` + `loaders.cache.in` (lector de SVG para los iconos).
//!
//! `loaders.cache` debe llevar rutas absolutas: se escribe al arrancar en la caché del usuario
//! a partir de la plantilla (`@RESOURCES@` = ruta de `Contents/Resources`).

use std::path::{Path, PathBuf};

/// Marcador de la plantilla `loaders.cache.in`.
pub(crate) const RESOURCES_MARK: &str = "@RESOURCES@";

/// `Contents/Resources` si el ejecutable está en `<algo>.app/Contents/MacOS/`.
pub(crate) fn resources_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    let is_bundle = macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && app.extension().is_some_and(|e| e == "app");
    is_bundle.then(|| contents.join("Resources"))
}

/// Variables de entorno para GTK dentro del bundle.
pub(crate) fn env_for(resources: &Path, loaders_cache: &Path) -> Vec<(&'static str, PathBuf)> {
    let share = resources.join("share");
    vec![
        ("GSETTINGS_SCHEMA_DIR", share.join("glib-2.0").join("schemas")),
        ("XDG_DATA_DIRS", share),
        ("GDK_PIXBUF_MODULE_FILE", loaders_cache.to_path_buf()),
        ("GTK_EXE_PREFIX", resources.to_path_buf()),
        ("GTK_DATA_PREFIX", resources.to_path_buf()),
    ]
}

/// La plantilla de `loaders.cache` con la ruta real del bundle.
pub(crate) fn render_cache(template: &str, resources: &Path) -> String {
    template.replace(RESOURCES_MARK, &resources.to_string_lossy())
}

/// Si se ejecuta desde `Cluer.app`, prepara el entorno de GTK. Devuelve qué pasó, para anotarlo
/// cuando ya haya registro. Hay que llamarla lo primero de `main`, antes de crear hilos.
pub(crate) fn prepare() -> Option<Result<PathBuf, String>> {
    let resources = resources_of(&std::env::current_exe().ok()?)?;
    Some(prepare_in(&resources))
}

fn prepare_in(resources: &Path) -> Result<PathBuf, String> {
    let template_path = resources.join("lib/gdk-pixbuf-2.0/2.10.0/loaders.cache.in");
    let template = std::fs::read_to_string(&template_path)
        .map_err(|e| format!("falta {}: {e}", template_path.display()))?;
    let home = std::env::var_os("HOME").ok_or("sin HOME")?;
    let cache_dir = Path::new(&home).join("Library/Caches/app.cluer.Cluer");
    std::fs::create_dir_all(&cache_dir).map_err(|e| format!("{}: {e}", cache_dir.display()))?;
    let cache = cache_dir.join("loaders.cache");
    std::fs::write(&cache, render_cache(&template, resources))
        .map_err(|e| format!("{}: {e}", cache.display()))?;
    for (key, value) in env_for(resources, &cache) {
        // SAFETY: se llama al principio de `main`, antes de crear ningún hilo (ni el registro ni GTK).
        unsafe { std::env::set_var(key, value) };
    }
    Ok(resources.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_resources_only_inside_an_app_bundle() {
        let exe = Path::new("/Applications/Cluer.app/Contents/MacOS/cluer");
        assert_eq!(resources_of(exe), Some(PathBuf::from("/Applications/Cluer.app/Contents/Resources")));
        assert_eq!(resources_of(Path::new("/Users/x/cluer/target/release/cluer")), None);
        assert_eq!(resources_of(Path::new("/x/Cluer/Contents/MacOS/cluer")), None, "sin .app");
        assert_eq!(resources_of(Path::new("cluer")), None);
    }

    #[test]
    fn env_and_cache_point_into_the_bundle() {
        let res = Path::new("/A/Cluer.app/Contents/Resources");
        let env = env_for(res, Path::new("/c/loaders.cache"));
        let get = |k: &str| env.iter().find(|(key, _)| *key == k).map(|(_, v)| v.clone());
        assert_eq!(get("GSETTINGS_SCHEMA_DIR"), Some(res.join("share/glib-2.0/schemas")));
        assert_eq!(get("GDK_PIXBUF_MODULE_FILE"), Some(PathBuf::from("/c/loaders.cache")));
        let cache = render_cache("\"@RESOURCES@/lib/x.so\"\n\"svg\"", res);
        assert_eq!(cache, "\"/A/Cluer.app/Contents/Resources/lib/x.so\"\n\"svg\"");
    }

    #[test]
    fn missing_template_is_reported() {
        let dir = std::env::temp_dir().join("cluer-bundle-test-missing");
        assert!(prepare_in(&dir).unwrap_err().contains("loaders.cache.in"));
    }
}
