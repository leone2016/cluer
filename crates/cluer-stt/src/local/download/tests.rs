//! Pruebas del descargador con un Hugging Face falso en 127.0.0.1 y archivos pequeños.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

use super::*;
use crate::local::models::Engine;

fn sha(bytes: &[u8]) -> &'static str {
    Box::leak(format!("{:x}", Sha256::digest(bytes)).into_boxed_str())
}

const A: &[u8] = b"hola";
const B: &[u8] = b"mundo!!";

fn model() -> &'static [LocalModel] {
    let files = Box::leak(Box::new([
        ModelFile { name: "a.txt", remote: "a.txt", size: 4, sha256: sha(A), from: None },
        ModelFile { name: "b.bin", remote: "onnx/b.bin", size: 7, sha256: sha(B), from: None },
        ModelFile { name: "c.bin", remote: "c.bin", size: 4, sha256: sha(A), from: Some(("org/otro", "r9")) },
    ]));
    Box::leak(Box::new([LocalModel {
        id: "mini",
        name: "Mini",
        size_mb: 1,
        description: "de prueba",
        folder: "mini-folder",
        repo: "org/mini",
        revision: "r2",
        older: &["r1"],
        files,
        engine: Engine::Parakeet,
        partials: None,
    }]))
}

/// Responde cada ruta con lo indicado (404 si no está) y anota las rutas pedidas.
async fn hub(routes: Vec<(&'static str, u16, &'static [u8])>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let routes: HashMap<_, _> = routes.into_iter().map(|(p, s, b)| (p.to_owned(), (s, b))).collect();
    let seen = Arc::new(Mutex::new(vec![]));
    let s = seen.clone();
    tokio::spawn(async move {
        loop {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 8192];
            let n = sock.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = req.split_whitespace().nth(1).unwrap_or("").to_owned();
            s.lock().unwrap().push(path.clone());
            let (status, body) = routes.get(&path).copied().unwrap_or((404, b"no"));
            let head =
                format!("HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
            sock.write_all(head.as_bytes()).await.unwrap();
            sock.write_all(body).await.unwrap();
        }
    });
    (url, seen)
}

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cluer-dl-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn store(name: &str, hub: &str, sources: Vec<PathBuf>) -> ModelStore {
    ModelStore {
        root: Some(tmp(name)),
        sources,
        hub: hub.into(),
        catalog: model(),
        http: Some(reqwest::Client::new()),
    }
}

/// Progreso anotado.
fn progress() -> (DownloadProgress, Arc<Mutex<Vec<f32>>>) {
    let seen = Arc::new(Mutex::new(vec![]));
    let s = seen.clone();
    (Box::new(move |f| s.lock().unwrap().push(f)), seen)
}

fn files_in(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map(|r| r.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

#[tokio::test]
async fn downloads_checks_and_removes_a_model() {
    let (url, seen) = hub(vec![
        ("/org/mini/resolve/r2/a.txt", 200, A),
        ("/org/mini/resolve/r2/onnx/b.bin", 200, B),
        ("/org/otro/resolve/r9/c.bin", 200, A),
    ])
    .await;
    let s = store("ok", &url, vec![]);
    assert!(!s.list()[0].installed);
    let (cb, steps) = progress();
    s.download("mini", cb).await.unwrap();
    let info = &s.list()[0];
    assert!(info.installed && info.name == "Mini" && info.size_mb == 1);
    let dir = s.root.clone().unwrap().join("mini-folder");
    assert_eq!(files_in(&dir), ["a.txt", "b.bin", "c.bin"], "sin restos .part");
    assert_eq!(std::fs::read(dir.join("b.bin")).unwrap(), B);
    let steps = steps.lock().unwrap().clone();
    assert_eq!(steps.last(), Some(&1.0));
    assert!(steps.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(seen.lock().unwrap().len(), 3);

    s.remove("mini").unwrap();
    assert!(!s.list()[0].installed);
    s.remove("mini").unwrap(); // ya no estaba: no es un error
    let _ = std::fs::remove_dir_all(s.root.unwrap());
}

#[tokio::test]
async fn falls_back_to_older_revisions() {
    let (url, seen) = hub(vec![
        ("/org/mini/resolve/r1/a.txt", 200, A),
        ("/org/mini/resolve/r2/onnx/b.bin", 200, B),
        ("/org/otro/resolve/r9/c.bin", 200, A),
    ])
    .await;
    let s = store("older", &url, vec![]);
    let (cb, _) = progress();
    s.download("mini", cb).await.unwrap();
    assert!(s.list()[0].installed);
    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen[..2], ["/org/mini/resolve/r2/a.txt", "/org/mini/resolve/r1/a.txt"]);
    let _ = std::fs::remove_dir_all(s.root.unwrap());
}

#[tokio::test]
async fn moved_files_wrong_bytes_and_server_errors_leave_nothing_installed() {
    let (url, _) = hub(vec![]).await;
    let s = store("gone", &url, vec![]);
    let (cb, _) = progress();
    let err = s.download("mini", cb).await.unwrap_err();
    assert!(matches!(err, AdapterError::Backend(m) if m.contains("ya no está")));

    // El archivo de otro repositorio también puede desaparecer.
    let (url, _) =
        hub(vec![("/org/mini/resolve/r2/a.txt", 200, A), ("/org/mini/resolve/r2/onnx/b.bin", 200, B)]).await;
    let s = store("gone2", &url, vec![]);
    let (cb, _) = progress();
    let err = s.download("mini", cb).await.unwrap_err();
    assert!(matches!(err, AdapterError::Backend(m) if m.contains("c.bin") && m.contains("ya no está")));

    let (url, _) = hub(vec![
        ("/org/mini/resolve/r2/a.txt", 200, b"HOLA"),
        ("/org/mini/resolve/r1/a.txt", 200, b"demasiado largo"),
    ])
    .await;
    let s = store("bad", &url, vec![]);
    let (cb, _) = progress();
    let err = s.download("mini", cb).await.unwrap_err();
    assert!(matches!(err, AdapterError::Backend(m) if m.contains("no es el esperado")));
    assert!(files_in(&s.root.clone().unwrap().join("mini-folder")).is_empty(), "ni el archivo ni el .part");
    assert!(!s.list()[0].installed);

    let (url, _) = hub(vec![("/org/mini/resolve/r2/a.txt", 500, b"boom")]).await;
    let s = store("500", &url, vec![]);
    let (cb, _) = progress();
    assert!(matches!(s.download("mini", cb).await, Err(AdapterError::Backend(m)) if m.contains("500")));

    let s = store("red", "http://127.0.0.1:9", vec![]);
    let (cb, _) = progress();
    assert!(matches!(s.download("mini", cb).await, Err(AdapterError::Backend(m)) if m.contains("conexión")));
}

#[tokio::test]
async fn copies_from_another_app_without_the_network() {
    let other = tmp("otra-app");
    let src = other.join("mini-folder");
    std::fs::create_dir_all(src.join("onnx")).unwrap();
    std::fs::write(src.join("a.txt"), A).unwrap();
    std::fs::write(src.join("onnx/b.bin"), B).unwrap();
    std::fs::write(src.join("c.bin"), A).unwrap();
    // Otra carpeta con un archivo de tamaño distinto: se ignora.
    let wrong = tmp("handy");
    std::fs::create_dir_all(wrong.join("mini-folder")).unwrap();
    std::fs::write(wrong.join("mini-folder/a.txt"), b"x").unwrap();

    let s = store("copy", "http://127.0.0.1:9", vec![wrong.clone(), other.clone()]);
    let (cb, steps) = progress();
    s.download("mini", cb).await.unwrap();
    assert!(s.list()[0].installed);
    assert_eq!(steps.lock().unwrap().last(), Some(&1.0));
    assert!(src.join("a.txt").exists(), "la carpeta de la otra app no se toca");
    // Descargar otra vez: ya está, se comprueba y no hace falta la red.
    let (cb, _) = progress();
    s.download("mini", cb).await.unwrap();
    for d in [other, wrong, s.root.unwrap()] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[tokio::test]
async fn unknown_models_and_no_data_folder() {
    let s = store("nada", "http://127.0.0.1:9", vec![]);
    let (cb, _) = progress();
    assert!(matches!(s.download("otro", cb).await, Err(AdapterError::Unsupported(m)) if m.contains("otro")));
    assert!(s.remove("otro").is_err());
    let none = ModelStore { root: None, ..s };
    assert!(!none.list()[0].installed);
    assert!(matches!(none.remove("mini"), Err(AdapterError::Unsupported(_))));
    assert!(format!("{none:?}").contains("ModelStore"));
    let real = ModelStore::default();
    assert_eq!(real.hub, HUB);
    assert_eq!(real.list().len(), models::CATALOG.len());
}

#[tokio::test]
async fn without_https_downloading_fails_instead_of_crashing() {
    let s = ModelStore { http: None, ..store("sin-tls", "http://127.0.0.1:9", vec![]) };
    let (cb, _) = progress();
    assert!(matches!(s.download("mini", cb).await, Err(AdapterError::Backend(_))));
    assert!(ModelStore::default().http.is_some(), "en un sistema normal hay HTTPS");
    assert!(format!("{:?}", crate::no_tls()).contains("HTTPS"));
    let _ = std::fs::remove_dir_all(s.root.unwrap());
}
