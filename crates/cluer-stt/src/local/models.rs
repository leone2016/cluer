//! Modelos de transcripción local: catálogo (de dónde se descargan y cómo se comprueban)
//! y dónde están en este equipo. Cluer no trae ninguno: se descargan desde Ajustes.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

/// Un archivo de un modelo: nombre al guardarlo, ruta en el repositorio, tamaño exacto y SHA-256.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelFile {
    pub name: &'static str,
    pub remote: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    /// Repositorio y revisión, si el archivo no está en el del modelo.
    pub from: Option<(&'static str, &'static str)>,
}

/// Con qué motor se ejecuta un modelo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Parakeet,
    Canary,
    Whisper,
}

/// Un modelo que se puede descargar y usar en este equipo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalModel {
    /// Lo que se guarda en la configuración (`stt.model`).
    pub id: &'static str,
    pub name: &'static str,
    /// Tamaño aproximado de la descarga.
    pub size_mb: u32,
    pub description: &'static str,
    /// Nombre de la carpeta dentro de `models/` (el mismo que usan Freefall y Handy).
    pub folder: &'static str,
    /// Repositorio de Hugging Face.
    pub repo: &'static str,
    /// Revisión fija: lo que se instala lo deciden los hashes, no la rama.
    pub revision: &'static str,
    /// Revisiones anteriores que también sirven estos archivos (los repos reescriben su historia).
    pub older: &'static [&'static str],
    pub files: &'static [ModelFile],
    pub engine: Engine,
    /// Cada cuánto re-transcribir la frase en curso para mostrarla mientras se habla. Whisper mira
    /// siempre 30 s de audio, así que cada parcial le cuesta lo mismo que una frase entera.
    pub partials: Option<Duration>,
}

/// Datos tomados de Freefall (`audio/local_speech.py`), que los verificó transcribiendo.
pub const PARAKEET_V3: LocalModel = LocalModel {
    id: "parakeet-v3",
    name: "Parakeet v3",
    size_mb: 670,
    description: "Recomendado. Preciso y rápido; 25 idiomas europeos (detecta el idioma solo).",
    folder: "parakeet-tdt-0.6b-v3-int8",
    repo: "istupakov/parakeet-tdt-0.6b-v3-onnx",
    revision: "676e7dfc730a954fba4463b3c03611ab513fa273",
    older: &["52f237ef8ceb35228717b31a9f689eec2b5d704b", "30888a17aa193ffcca9f8c9348bc03cee370bcc5"],
    files: &[
        ModelFile {
            name: "config.json",
            remote: "config.json",
            size: 131,
            sha256: "7bca5613d27a6afbd685bc7fed04a216e75370c5e62db1d14dbd97bbdc8b29cd",
            from: None,
        },
        ModelFile {
            name: "vocab.txt",
            remote: "vocab.txt",
            size: 93_939,
            sha256: "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d",
            from: None,
        },
        ModelFile {
            name: "decoder_joint-model.int8.onnx",
            remote: "decoder_joint-model.int8.onnx",
            size: 18_202_004,
            sha256: "eea7483ee3d1a30375daedc8ed83e3960c91b098812127a0d99d1c8977667a70",
            from: None,
        },
        ModelFile {
            name: "encoder-model.int8.onnx",
            remote: "encoder-model.int8.onnx",
            size: 652_183_999,
            sha256: "6139d2fa7e1b086097b277c7149725edbab89cc7c7ae64b23c741be4055aff09",
            from: None,
        },
    ],
    engine: Engine::Parakeet,
    partials: Some(Duration::from_secs(1)),
};

const fn file(name: &'static str, remote: &'static str, size: u64, sha256: &'static str) -> ModelFile {
    ModelFile { name, remote, size, sha256, from: None }
}

/// El int8 se inventa texto en CPUs sin VNNI (Intel), así que Freefall combina el codificador
/// completo con el decodificador int8. Lleva el preprocesado `NeMo` del repositorio de Parakeet.
pub const CANARY_FLASH: LocalModel = LocalModel {
    id: "canary-180m-flash",
    name: "Canary 180M Flash",
    size_mb: 583,
    description: "El más rápido, pero se le escapan más palabras. Inglés, alemán, español o francés \
                  (el primero de tus idiomas que conozca).",
    folder: "canary-180m-flash-mix",
    repo: "istupakov/canary-180m-flash-onnx",
    revision: "a5a8427ca53ed2a2f3e7ef61b7bb5fe9c77b50cb",
    older: &[],
    files: &[
        file(
            "config.json",
            "config.json",
            193,
            "9aaa81c1b2c812b338e9ad4fbe008ce5e8f0dea54adcf7730b5409af0e494734",
        ),
        file(
            "vocab.txt",
            "vocab.txt",
            53_555,
            "2dae6fc7815f9640645e0c765522b278ee0cef49b482d91f6913e334628d3e77",
        ),
        file(
            "decoder-model.mix.onnx",
            "decoder-model.int8.onnx",
            85_230_868,
            "ee46ef52e0c998483814808e6fac5e7bb004e1356aadd478b237fb15798fc5bd",
        ),
        file(
            "encoder-model.mix.onnx",
            "encoder-model.onnx",
            497_185_209,
            "26bb3b5d51019dc52ab2896204e39544b1df38612c36a9f653db44380fa37bff",
        ),
        ModelFile {
            name: "nemo128.onnx",
            remote: "nemo128.onnx",
            size: 139_764,
            sha256: "a9fde1486ebfcc08f328d75ad4610c67835fea58c73ba57e3209a6f6cf019e9f",
            from: Some((PARAKEET_V3.repo, PARAKEET_V3.revision)),
        },
    ],
    engine: Engine::Canary,
    partials: Some(Duration::from_secs(1)),
};

pub const WHISPER_SMALL: LocalModel = LocalModel {
    id: "whisper-small",
    name: "Whisper Small",
    size_mb: 300,
    description: "El más pequeño; 99 idiomas. Más lento que Parakeet y flojo con palabras sueltas.",
    folder: "whisper-small-q4",
    repo: "onnx-community/whisper-small",
    revision: "36050c46d777d46dc4b5f43f6d90574fc38f8732",
    older: &[],
    files: &[
        file(
            "config.json",
            "config.json",
            2227,
            "457854d452f17661e197d74aee12b8e74fb75ba30ebfaa7426d0d61ea1e08a18",
        ),
        file(
            "vocab.json",
            "vocab.json",
            1_036_584,
            "50d6a919f0a0601d56a04eb583c780d18553aa388254ba3158eb6a00f13e2c1a",
        ),
        file(
            "added_tokens.json",
            "added_tokens.json",
            34_604,
            "9715fd2243b6f06a5858b5e32950d2853f73dd5bc201aafcf76f5082a2d8acd1",
        ),
        file(
            "encoder_model_q4.onnx",
            "onnx/encoder_model_q4.onnx",
            66_182_104,
            "9f088ad0fe15ba2cf094c9fb22ac7fe1111fc9ef317c1e4d1f6a3bca38a931ba",
        ),
        file(
            "decoder_model_merged_q4.onnx",
            "onnx/decoder_model_merged_q4.onnx",
            233_149_327,
            "795c61b344576719c2b249cc9911c78b4cc552c8c6a5407be21a3380a0791b13",
        ),
    ],
    engine: Engine::Whisper,
    partials: Some(Duration::from_secs(3)),
};

pub const WHISPER_TURBO: LocalModel = LocalModel {
    id: "whisper-turbo",
    name: "Whisper Turbo",
    size_mb: 760,
    description: "Preciso; 99 idiomas. El más lento: pide un equipo reciente y bastante memoria.",
    folder: "whisper-large-v3-turbo-q4",
    repo: "onnx-community/whisper-large-v3-turbo",
    revision: "360ebcde2559d60bb474678be3c1de9ef347d01a",
    older: &[],
    files: &[
        file(
            "config.json",
            "config.json",
            1332,
            "35cd83669f75bc2867f3b3a4461850392d5e308cd6ea951c3700539883c28df1",
        ),
        file(
            "vocab.json",
            "vocab.json",
            1_036_558,
            "e2aa043ef015641d363d8288e7c241c85e36a5c761fb303598e0710233344387",
        ),
        file(
            "added_tokens.json",
            "added_tokens.json",
            34_648,
            "3c51f66c4c21f9e126970078f11ae77a78c74aee8df606ee9daba86e467108e0",
        ),
        file(
            "encoder_model_q4.onnx",
            "onnx/encoder_model_q4.onnx",
            424_942_775,
            "7e64b20dd7b556cb7a2c1c65d9fbf31af985323c006f993d2a9dd10083547d78",
        ),
        file(
            "decoder_model_merged_q4.onnx",
            "onnx/decoder_model_merged_q4.onnx",
            334_147_222,
            "8b933ac24074a24a1635084d06a4ed37e387ef22d980f184a5fc27418e9ceeb8",
        ),
    ],
    engine: Engine::Whisper,
    partials: None,
};

/// Catálogo, en el orden en que se muestra (el de Freefall).
pub const CATALOG: &[LocalModel] = &[PARAKEET_V3, CANARY_FLASH, WHISPER_SMALL, WHISPER_TURBO];

pub fn find(id: &str) -> Option<&'static LocalModel> {
    CATALOG.iter().find(|m| m.id == id)
}

impl LocalModel {
    pub fn total_bytes(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
}

/// Carpeta de modelos de Cluer dentro de la de datos del sistema.
pub fn models_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("cluer").join("models")
}

/// Carpetas de otras apps que pueden tener los mismos archivos: se **copian** de ahí
/// (comprobando el hash) en vez de descargarlos. Cluer nunca usa ni borra esas carpetas.
pub fn copy_sources(data_dir: &Path) -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        vec![data_dir.join("Freefall").join("models"), data_dir.join("com.pais.handy").join("models")]
    } else {
        vec![]
    }
}

/// Carpeta de modelos de Cluer en este equipo.
pub fn default_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| models_dir(&d))
}

/// Carpeta donde está `model` completo dentro de `root`. Solo se miran los tamaños:
/// los hashes se comprobaron al escribir los archivos.
pub fn locate(model: &LocalModel, root: &Path) -> Option<PathBuf> {
    let dir = root.join(model.folder);
    let complete = model
        .files
        .iter()
        .all(|f| std::fs::metadata(dir.join(f.name)).is_ok_and(|m| m.is_file() && m.len() == f.size));
    complete.then_some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cluer-models-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn catalog_ids_are_unique_and_findable() {
        assert_eq!(find("parakeet-v3"), Some(&PARAKEET_V3));
        assert!(find("nada").is_none());
        let mut ids: Vec<_> = CATALOG.iter().map(|m| m.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len());
        assert_eq!(PARAKEET_V3.total_bytes(), 670_480_073);
        assert!(CATALOG.iter().flat_map(|m| m.files).all(|f| f.sha256.len() == 64));
        for m in CATALOG {
            // El tamaño que se muestra es el de verdad (en MB, redondeado).
            assert_eq!(u64::from(m.size_mb), (m.total_bytes() + 500_000) / 1_000_000, "{}", m.name);
            let mut folders: Vec<_> = CATALOG.iter().map(|m| m.folder).collect();
            folders.dedup();
            assert_eq!(folders.len(), CATALOG.len());
        }
        assert_eq!(find("whisper-turbo").map(|m| m.engine), Some(Engine::Whisper));
    }

    #[test]
    fn folders() {
        assert_eq!(models_dir(Path::new("/datos")), Path::new("/datos/cluer/models"));
        let sources = copy_sources(Path::new("/datos"));
        assert_eq!(sources.len(), if cfg!(target_os = "macos") { 2 } else { 0 });
        assert!(default_dir().is_some());
    }

    #[test]
    fn a_model_counts_only_when_all_its_files_have_their_size() {
        let root = tmp("locate");
        assert!(locate(&PARAKEET_V3, &root).is_none());
        let dir = root.join(PARAKEET_V3.folder);
        std::fs::create_dir_all(&dir).unwrap();
        for f in PARAKEET_V3.files {
            // Archivos dispersos del tamaño exacto, sin escribir 650 MB.
            std::fs::File::create(dir.join(f.name)).unwrap().set_len(f.size).unwrap();
        }
        assert_eq!(locate(&PARAKEET_V3, &root), Some(dir.clone()));
        std::fs::File::create(dir.join("vocab.txt")).unwrap().set_len(10).unwrap();
        assert!(locate(&PARAKEET_V3, &root).is_none(), "un archivo a medias no cuenta");
        let _ = std::fs::remove_dir_all(root);
    }
}
