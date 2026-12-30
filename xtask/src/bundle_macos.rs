//! `cargo xtask package` en macOS: arma `target/dist/Cluer.app` y `cluer-<versión>-macos-arm64.dmg`.
//!
//! 1. Copia el binario `--release` y el icono (`packaging/macos/Cluer.icns`).
//! 2. Escribe `Info.plist` (textos de permisos, `LSUIElement`).
//! 3. Mete GTK dentro: copia cada `.dylib` que no es del sistema a `Contents/Frameworks` y
//!    cambia las rutas a `@executable_path/../Frameworks/…` (lo que haría `dylibbundler`).
//! 4. Recursos de GTK: esquemas de ajustes y el lector de SVG de gdk-pixbuf (con la plantilla
//!    `loaders.cache.in` que completa `apps/cluer/src/bundle.rs` al arrancar).
//! 5. Firma local (ad-hoc) con hardened runtime y los entitlements de `packaging/macos`.
//!    Sin cuenta de Apple Developer no hay notarización: en otro Mac, la primera vez, Ajustes del
//!    Sistema → Privacidad y seguridad → «Abrir igualmente».
//! 6. `.dmg` con un acceso directo a `/Applications`.

use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use crate::version::Version;

const APP: &str = "Cluer.app";
const EXE: &str = "cluer";
const BUNDLE_ID: &str = "app.cluer.Cluer";
const HOMEBREW: &str = "/opt/homebrew";
const PIXBUF_DIR: &str = "lib/gdk-pixbuf-2.0/2.10.0";
const SVG_LOADER: &str = "libpixbufloader_svg.so";
/// Marcador que sustituye `apps/cluer/src/bundle.rs` por la ruta real de `Contents/Resources`.
const RESOURCES_MARK: &str = "@RESOURCES@";

fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(cmd).args(args).output().map_err(|e| format!("no se pudo ejecutar {cmd}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!("`{cmd} {}` falló: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()))
    }
}

fn io<T>(what: &Path, r: std::io::Result<T>) -> Result<T, String> {
    r.map_err(|e| format!("{}: {e}", what.display()))
}

fn path_str(p: &Path) -> Result<&str, String> {
    p.to_str().ok_or_else(|| format!("ruta no UTF-8: {}", p.display()))
}

/// `Info.plist` del bundle.
pub(crate) fn info_plist(v: &Version, min_os: &str) -> String {
    let (short, build) = (v.mac_short(), v.mac_build());
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Cluer</string>
    <key>CFBundleDisplayName</key><string>Cluer</string>
    <key>CFBundleIdentifier</key><string>{BUNDLE_ID}</string>
    <key>CFBundleExecutable</key><string>{EXE}</string>
    <key>CFBundleIconFile</key><string>Cluer</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>{short}</string>
    <key>CFBundleVersion</key><string>{build}</string>
    <key>CFBundleDevelopmentRegion</key><string>es</string>
    <key>LSMinimumSystemVersion</key><string>{min_os}</string>
    <key>LSUIElement</key><true/>
    <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSMicrophoneUsageDescription</key><string>Cluer escucha tu micrófono para transcribir lo que dices durante la sesión.</string>
    <key>NSAudioCaptureUsageDescription</key><string>Cluer escucha el audio del sistema para transcribir lo que dice la otra persona.</string>
</dict>
</plist>
"#
    )
}

/// Dependencias de un binario según `otool -L`, sin su propio id (la primera línea en un `.dylib`).
pub(crate) fn parse_otool(output: &str, own_id: Option<&str>) -> Vec<String> {
    output
        .lines()
        .skip(1)
        .filter_map(|l| l.trim().split(" (compatibility").next().map(str::trim))
        .filter(|d| !d.is_empty() && Some(*d) != own_id)
        .map(str::to_owned)
        .collect()
}

/// `true` si hay que meterla en el bundle (no es del sistema).
pub(crate) fn must_bundle(dep: &str) -> bool {
    !(dep.starts_with("/System/") || dep.starts_with("/usr/lib/") || dep.starts_with("@executable_path/"))
}

/// Ruta real de una dependencia (`@loader_path` / `@rpath` relativas al archivo original).
fn resolve(dep: &str, original: &Path) -> Option<PathBuf> {
    let dir = original.parent()?;
    let candidates: Vec<PathBuf> = if let Some(rest) = dep.strip_prefix("@loader_path/") {
        vec![dir.join(rest)]
    } else if let Some(rest) = dep.strip_prefix("@rpath/") {
        vec![dir.join(rest), Path::new(HOMEBREW).join("lib").join(rest)]
    } else {
        vec![PathBuf::from(dep)]
    };
    candidates.into_iter().find(|c| c.exists())
}

fn bundled_name(name: &str) -> String {
    format!("@executable_path/../Frameworks/{name}")
}

/// Copia las dependencias de `roots` (y las de ellas) a `frameworks` y reescribe las rutas.
/// `roots` = (archivo dentro del bundle, archivo original de donde salió).
fn bundle_dylibs(roots: Vec<(PathBuf, PathBuf)>, frameworks: &Path) -> Result<usize, String> {
    let mut queue: VecDeque<(PathBuf, PathBuf)> = roots.into();
    let mut copied = BTreeSet::new();
    while let Some((file, original)) = queue.pop_front() {
        let file_s = path_str(&file)?.to_owned();
        let own_id = run("/usr/bin/otool", &["-D", &file_s])?.lines().nth(1).map(str::to_owned);
        let deps = parse_otool(&run("/usr/bin/otool", &["-L", &file_s])?, own_id.as_deref());
        for dep in deps.iter().filter(|d| must_bundle(d)) {
            let Some(real) = resolve(dep, &original) else {
                return Err(format!("{}: no encuentro {dep}", file.display()));
            };
            let name = real.file_name().and_then(|n| n.to_str()).ok_or("nombre de librería raro")?.to_owned();
            let target = frameworks.join(&name);
            if copied.insert(name.clone()) {
                io(&target, fs::copy(&real, &target))?;
                let mut perm = io(&target, fs::metadata(&target))?.permissions();
                #[allow(clippy::permissions_set_readonly_false)] // hay que poder reescribirla
                perm.set_readonly(false);
                io(&target, fs::set_permissions(&target, perm))?;
                run("/usr/bin/install_name_tool", &["-id", &bundled_name(&name), path_str(&target)?])?;
                queue.push_back((target, real.clone()));
            }
            run("/usr/bin/install_name_tool", &["-change", dep, &bundled_name(&name), &file_s])?;
        }
    }
    Ok(copied.len())
}

/// Versión mínima de macOS que pide un binario (`minos` de `otool -l`): la más alta si hay varias.
pub(crate) fn parse_minos(otool_l: &str) -> Option<(u32, u32)> {
    otool_l
        .lines()
        .filter_map(|l| l.trim().strip_prefix("minos "))
        .filter_map(|v| {
            let mut it = v.trim().split('.');
            Some((it.next()?.parse().ok()?, it.next().unwrap_or("0").parse().ok()?))
        })
        .max()
}

/// La macOS mínima del bundle: la más alta que pida alguno de sus binarios.
fn min_os(files: &[PathBuf]) -> Result<String, String> {
    let mut min = (13, 0);
    for f in files {
        if let Some(v) = parse_minos(&run("/usr/bin/otool", &["-l", path_str(f)?])?) {
            min = min.max(v);
        }
    }
    Ok(format!("{}.{}", min.0, min.1))
}

/// Esquemas de GTK 4 compilados (los pide GTK para sus ajustes).
fn schemas(resources: &Path) -> Result<(), String> {
    let src = Path::new(HOMEBREW).join("share/glib-2.0/schemas");
    let dst = resources.join("share/glib-2.0/schemas");
    io(&dst, fs::create_dir_all(&dst))?;
    for entry in io(&src, fs::read_dir(&src))? {
        let path = io(&src, entry)?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if name.starts_with("org.gtk.gtk4.Settings.") && name.ends_with(".gschema.xml") {
            io(&path, fs::copy(&path, dst.join(name)))?;
        }
    }
    run("glib-compile-schemas", &[path_str(&dst)?]).map(|_| ())
}

/// Lector de SVG de gdk-pixbuf y su `loaders.cache.in`. Devuelve (copia, original) del lector.
fn pixbuf(resources: &Path) -> Result<(PathBuf, PathBuf), String> {
    let original = Path::new(HOMEBREW).join(PIXBUF_DIR).join("loaders").join(SVG_LOADER);
    let dir = resources.join(PIXBUF_DIR);
    let loaders = dir.join("loaders");
    io(&loaders, fs::create_dir_all(&loaders))?;
    let copy = loaders.join(SVG_LOADER);
    io(&copy, fs::copy(&original, &copy))?;
    // Su id seguía siendo la ruta de Homebrew: no se usa al cargarlo, pero así no queda ninguna.
    run(
        "/usr/bin/install_name_tool",
        &[
            "-id",
            &format!("@executable_path/../Resources/{PIXBUF_DIR}/loaders/{SVG_LOADER}"),
            path_str(&copy)?,
        ],
    )?;
    // Se consulta el lector original (el copiado aún apunta a librerías que se mueven después) y
    // su ruta se cambia por la del bundle, con el marcador en lugar de `Contents/Resources`.
    let cache = run("gdk-pixbuf-query-loaders", &[path_str(&original)?])?;
    let inside = format!("{RESOURCES_MARK}/{PIXBUF_DIR}/loaders/{SVG_LOADER}");
    let template = cache.replace(path_str(&original)?, &inside);
    if !template.contains(&inside) {
        return Err(format!("gdk-pixbuf-query-loaders no reconoció {}", original.display()));
    }
    let file = dir.join("loaders.cache.in");
    io(&file, fs::write(&file, template))?;
    Ok((copy, original))
}

/// Firma local: cada librería y luego la app, con hardened runtime y entitlements.
fn sign(app: &Path, frameworks: &Path, extra: &[PathBuf], entitlements: &Path) -> Result<(), String> {
    let mut files: Vec<PathBuf> =
        io(frameworks, fs::read_dir(frameworks))?.filter_map(Result::ok).map(|e| e.path()).collect();
    files.extend_from_slice(extra);
    for f in &files {
        run("/usr/bin/codesign", &["--force", "--sign", "-", "--timestamp=none", path_str(f)?])?;
    }
    run(
        "/usr/bin/codesign",
        &[
            "--force",
            "--sign",
            "-",
            "--timestamp=none",
            "--options",
            "runtime",
            "--entitlements",
            path_str(entitlements)?,
            path_str(app)?,
        ],
    )?;
    run("/usr/bin/codesign", &["--verify", "--strict", path_str(app)?]).map(|_| ())
}

/// `arm64` o `x86_64`, como en los nombres de los instaladores.
fn arch() -> &'static str {
    if cfg!(target_arch = "aarch64") { "arm64" } else { "x86_64" }
}

fn dmg(dist: &Path, app: &Path, v: &Version) -> Result<PathBuf, String> {
    let stage = dist.join("dmg");
    if stage.exists() {
        io(&stage, fs::remove_dir_all(&stage))?;
    }
    io(&stage, fs::create_dir_all(&stage))?;
    run("/usr/bin/ditto", &[path_str(app)?, path_str(&stage.join(APP))?])?;
    io(&stage, std::os::unix::fs::symlink("/Applications", stage.join("Applications")))?;
    let out = dist.join(v.file_name(&format!("macos-{}", arch()), "dmg"));
    run(
        "/usr/bin/hdiutil",
        &[
            "create",
            "-volname",
            "Cluer",
            "-srcfolder",
            path_str(&stage)?,
            "-ov",
            "-format",
            "UDZO",
            path_str(&out)?,
        ],
    )?;
    io(&stage, fs::remove_dir_all(&stage))?;
    Ok(out)
}

/// Arma `target/dist/Cluer.app` y el `.dmg`. El binario `--release` ya debe estar compilado.
pub(crate) fn bundle(root: &Path, v: &Version) -> Result<(), String> {
    let dist = root.join("target/dist");
    let app = dist.join(APP);
    if app.exists() {
        io(&app, fs::remove_dir_all(&app))?;
    }
    let contents = app.join("Contents");
    let (macos, frameworks, resources) =
        (contents.join("MacOS"), contents.join("Frameworks"), contents.join("Resources"));
    for d in [&macos, &frameworks, &resources] {
        io(d, fs::create_dir_all(d))?;
    }
    let built = root.join("target/release").join(EXE);
    let exe = macos.join(EXE);
    io(&exe, fs::copy(&built, &exe))?;
    let icon = root.join("packaging/macos/Cluer.icns");
    io(&icon, fs::copy(&icon, resources.join("Cluer.icns")))?;
    schemas(&resources)?;
    let (loader, loader_original) = pixbuf(&resources)?;
    let n = bundle_dylibs(vec![(exe.clone(), built), (loader.clone(), loader_original)], &frameworks)?;
    println!("→ {n} librerías de GTK dentro del bundle");
    let mut binaries = vec![exe.clone(), loader.clone()];
    for e in io(&frameworks, fs::read_dir(&frameworks))?.flatten() {
        binaries.push(e.path());
    }
    let min = min_os(&binaries)?;
    println!("→ macOS mínimo: {min} (lo piden las librerías de Homebrew de esta máquina)");
    let plist = contents.join("Info.plist");
    io(&plist, fs::write(&plist, info_plist(v, &min)))?;
    sign(&app, &frameworks, &[loader], &root.join("packaging/macos/entitlements.plist"))?;
    let image = dmg(&dist, &app, v)?;
    println!("→ {}\n→ {}", app.display(), image.display());
    println!(
        "  Firma local (sin notarizar): en otro Mac, la primera vez Ajustes del Sistema → Privacidad y \
         seguridad → «Abrir igualmente»."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn otool_output_is_parsed() {
        let out = "/x/libfoo.dylib:\n\t/opt/homebrew/lib/libfoo.dylib (compatibility version 1.0.0)\n\t/opt/homebrew/opt/glib/lib/libglib-2.0.0.dylib (compatibility version 9001.0.0, current version 9001.3.0)\n\t/usr/lib/libSystem.B.dylib (compatibility version 1.0.0)\n";
        let deps = parse_otool(out, Some("/opt/homebrew/lib/libfoo.dylib"));
        assert_eq!(deps, ["/opt/homebrew/opt/glib/lib/libglib-2.0.0.dylib", "/usr/lib/libSystem.B.dylib"]);
        assert!(must_bundle(&deps[0]));
        assert!(!must_bundle(&deps[1]));
        assert!(!must_bundle("/System/Library/Frameworks/AppKit.framework/AppKit"));
        assert!(!must_bundle("@executable_path/../Frameworks/libglib-2.0.0.dylib"));
    }

    #[test]
    fn plist_has_permissions_and_no_dock_icon() {
        let v = Version::parse("vcluer-2026-12-30-08.30.05").unwrap();
        let p = info_plist(&v, "15.0");
        assert!(p.contains("NSMicrophoneUsageDescription") && p.contains("NSAudioCaptureUsageDescription"));
        assert!(p.contains("<key>LSUIElement</key><true/>"));
        assert!(p.contains("<string>2026.12.30</string>") && p.contains("<string>20261230.83005</string>"));
        assert!(
            p.contains("<key>LSMinimumSystemVersion</key><string>15.0</string>") && p.contains(BUNDLE_ID)
        );
    }

    #[test]
    fn minimum_os_is_read_from_otool() {
        let out = "Load command 9\n      cmd LC_BUILD_VERSION\n platform 1\n    minos 14.0\n      sdk 15.2\n    minos 15.4\n";
        assert_eq!(parse_minos(out), Some((15, 4)));
        assert_eq!(parse_minos("    minos 27\n"), Some((27, 0)));
        assert_eq!(parse_minos("nada"), None);
    }
}
