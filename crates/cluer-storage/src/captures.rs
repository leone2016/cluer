//! Capturas de las sesiones en archivos WebP: `dirs::data_dir()/cluer/captures/<sesión>/<archivo>`.
//! La base de datos solo guarda el nombre. WebP con pérdida (calidad 80): ~30 % menos que el JPEG
//! que se manda al asistente y el texto se sigue leyendo bien.

use std::path::{Path, PathBuf};

use cluer_domain::{
    AdapterError,
    model::{RgbaImage, Screenshot, SessionId},
    ports::CaptureStore,
};

/// Calidad WebP (0–100).
pub(crate) const WEBP_QUALITY: f32 = 80.0;

fn backend(what: &str, e: impl std::fmt::Display) -> AdapterError {
    AdapterError::Backend(format!("{what}: {e}"))
}

/// Solo nombres simples: nada de `..`, `/` ni rutas absolutas dentro de la carpeta de capturas.
fn safe_name(name: &str) -> Result<&str, AdapterError> {
    let ok = !name.is_empty()
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok { Ok(name) } else { Err(AdapterError::Backend(format!("nombre de captura no válido: {name:?}"))) }
}

/// JPEG/PNG → WebP.
pub(crate) fn to_webp(bytes: &[u8]) -> Result<Vec<u8>, AdapterError> {
    let img = image::load_from_memory(bytes).map_err(|e| backend("captura ilegible", e))?.to_rgb8();
    let webp = webp::Encoder::from_rgb(img.as_raw(), img.width(), img.height()).encode(WEBP_QUALITY);
    Ok(webp.to_vec())
}

/// WebP → RGBA para mostrar.
pub(crate) fn from_webp(bytes: &[u8]) -> Result<RgbaImage, AdapterError> {
    let decoded = webp::Decoder::new(bytes)
        .decode()
        .ok_or_else(|| AdapterError::Backend("la captura guardada no es un WebP válido".into()))?;
    let rgba = decoded.to_image().to_rgba8();
    Ok(RgbaImage { width: rgba.width(), height: rgba.height(), pixels: rgba.into_raw() })
}

#[derive(Debug, Clone)]
pub struct FileCaptureStore {
    root: PathBuf,
}

impl FileCaptureStore {
    /// En la carpeta de datos del usuario (junto a `sessions.db`).
    pub fn platform() -> Result<Self, AdapterError> {
        let root = dirs::data_dir()
            .ok_or_else(|| AdapterError::Backend("no hay carpeta de datos del usuario".into()))?
            .join("cluer")
            .join("captures");
        Ok(Self::at(root))
    }

    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn session_dir(&self, session: &SessionId) -> Result<PathBuf, AdapterError> {
        Ok(self.root.join(safe_name(&session.0)?))
    }

    fn file(&self, session: &SessionId, file: &str) -> Result<PathBuf, AdapterError> {
        Ok(self.session_dir(session)?.join(safe_name(file)?))
    }

    pub fn location(&self) -> &Path {
        &self.root
    }
}

impl CaptureStore for FileCaptureStore {
    fn save(&self, session: &SessionId, file: &str, shot: &Screenshot) -> Result<(), AdapterError> {
        let path = self.file(session, file)?;
        let webp = to_webp(&shot.bytes)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| backend(&dir.display().to_string(), e))?;
        }
        // Primero a un temporal y luego se renombra: nunca queda un archivo a medias.
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, webp).map_err(|e| backend(&tmp.display().to_string(), e))?;
        std::fs::rename(&tmp, &path).map_err(|e| backend(&path.display().to_string(), e))
    }

    fn load(&self, session: &SessionId, file: &str) -> Result<RgbaImage, AdapterError> {
        let path = self.file(session, file)?;
        let bytes = std::fs::read(&path).map_err(|e| backend(&path.display().to_string(), e))?;
        from_webp(&bytes)
    }

    fn delete_session(&self, session: &SessionId) -> Result<(), AdapterError> {
        let dir = self.session_dir(session)?;
        match std::fs::remove_dir_all(&dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(backend(&dir.display().to_string(), e)),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{io::Cursor, time::SystemTime};

    use cluer_domain::model::ImageFormat;

    use super::*;

    /// JPEG de prueba: mitad roja, mitad azul.
    fn jpeg(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, _| {
            if x < w / 2 { image::Rgb([220, 20, 20]) } else { image::Rgb([20, 20, 220]) }
        });
        let mut out = Cursor::new(vec![]);
        image::DynamicImage::ImageRgb8(img).write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
        out.into_inner()
    }

    fn shot(bytes: Vec<u8>) -> Screenshot {
        Screenshot { format: ImageFormat::Jpeg, width: 64, height: 32, bytes, taken_at: SystemTime::now() }
    }

    #[test]
    fn saves_webp_and_reads_it_back() {
        let dir = std::env::temp_dir().join(format!("cluer-captures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = FileCaptureStore::at(&dir);
        assert_eq!(store.location(), dir.as_path());
        let id = SessionId("s-1".into());
        store.save(&id, "c-1.webp", &shot(jpeg(64, 32))).unwrap();
        let on_disk = std::fs::read(dir.join("s-1").join("c-1.webp")).unwrap();
        assert_eq!(on_disk.get(..4), Some(&b"RIFF"[..]));
        assert_eq!(on_disk.get(8..12), Some(&b"WEBP"[..]));

        let img = store.load(&id, "c-1.webp").unwrap();
        assert_eq!((img.width, img.height), (64, 32));
        assert_eq!(img.pixels.len(), 64 * 32 * 4);
        // Píxel de la izquierda: sigue siendo rojo (con pérdida, pero reconocible).
        let px = &img.pixels[..4];
        assert!(px[0] > 150 && px[2] < 100, "{px:?}");

        assert!(store.load(&id, "no-existe.webp").is_err());
        store.delete_session(&id).unwrap();
        assert!(!dir.join("s-1").exists());
        store.delete_session(&id).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_bad_input() {
        let store = FileCaptureStore::at(std::env::temp_dir().join("cluer-captures-bad"));
        let id = SessionId("s".into());
        for name in ["../x.webp", "a/b.webp", ".oculto", ""] {
            assert!(store.save(&id, name, &shot(jpeg(4, 4))).is_err(), "{name}");
        }
        assert!(store.load(&SessionId("../fuera".into()), "c.webp").is_err());
        assert!(store.save(&id, "c.webp", &shot(b"no es una imagen".to_vec())).is_err());
        assert!(from_webp(b"RIFF....").is_err());
        assert!(FileCaptureStore::platform().unwrap().location().ends_with("captures"));
    }
}
