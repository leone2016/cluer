//! # cluer-updates
//!
//! El último release **publicado** de Cluer en GitHub (`/releases/latest`, que nunca devuelve
//! borradores ni pre-releases). Sin cuenta ni token: la API pública admite 60 consultas por hora
//! y por IP, y Cluer mira al arrancar y cada 6 horas. No se envía nada de la persona: solo la
//! petición, con `User-Agent: cluer`.

use std::time::Duration;

use async_trait::async_trait;
use cluer_domain::{
    AdapterError,
    error::AdapterResult,
    ports::{Release, ReleaseAsset, UpdateSource},
};
use serde_json::Value;

/// Repositorio de los releases.
pub const REPO: &str = "leone2016/cluer";
const API: &str = "https://api.github.com";

#[derive(Debug)]
pub struct GithubReleases {
    api: String,
    repo: String,
}

impl Default for GithubReleases {
    fn default() -> Self {
        Self::new(API, REPO)
    }
}

impl GithubReleases {
    pub fn new(api: &str, repo: &str) -> Self {
        Self { api: api.trim_end_matches('/').to_owned(), repo: repo.to_owned() }
    }
}

/// Respuesta de `/releases/latest` → release. `None` si le falta el tag.
pub fn parse_release(v: &Value) -> Option<Release> {
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    Some(Release {
        tag: text(v, "tag_name")?,
        page: text(v, "html_url").unwrap_or_default(),
        assets: v
            .get("assets")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|a| {
                        Some(ReleaseAsset { name: text(a, "name")?, url: text(a, "browser_download_url")? })
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}

fn failed(e: impl std::fmt::Display) -> AdapterError {
    AdapterError::Backend(format!("no se pudo comprobar si hay una versión nueva: {e}"))
}

/// Programa del sistema que abre un enlace en el navegador.
fn opener() -> &'static str {
    if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    }
}

#[async_trait]
impl UpdateSource for GithubReleases {
    async fn latest(&self) -> AdapterResult<Option<Release>> {
        let http = reqwest::Client::builder().timeout(Duration::from_secs(15)).build().map_err(failed)?;
        let resp = http
            .get(format!("{}/repos/{}/releases/latest", self.api, self.repo))
            .header("User-Agent", "cluer")
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .map_err(failed)?;
        // 404: el repo todavía no tiene ningún release publicado.
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Err(failed(format!("GitHub respondió {}", resp.status())));
        }
        let v: Value = resp.json().await.map_err(failed)?;
        Ok(parse_release(&v))
    }

    fn open(&self, url: &str) -> AdapterResult<()> {
        if !url.starts_with("https://") {
            return Err(AdapterError::Backend(format!("enlace no válido: {url}")));
        }
        let status = std::process::Command::new(opener())
            .arg(url)
            .status()
            .map_err(|e| AdapterError::Backend(format!("no se pudo abrir el navegador: {e}")))?;
        // `explorer` devuelve 1 aunque abra bien el enlace.
        if status.success() || opener() == "explorer" {
            Ok(())
        } else {
            Err(AdapterError::Backend(format!("no se pudo abrir el navegador ({status})")))
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    use super::*;

    /// Responde siempre lo mismo y devuelve la URL base.
    async fn github(status: u16, body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            loop {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = vec![0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap();
                let req = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                assert!(
                    req.starts_with("get /repos/o/r/releases/latest ") && req.contains("user-agent: cluer")
                );
                let head = format!(
                    "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                sock.write_all(head.as_bytes()).await.unwrap();
                sock.write_all(body.as_bytes()).await.unwrap();
            }
        });
        url
    }

    #[test]
    fn releases_are_parsed() {
        let v = json!({
            "tag_name": "vcluer-2027-01-01-00.00.00",
            "html_url": "https://github.com/o/r/releases/tag/x",
            "assets": [
                {"name": "cluer-x-macos-arm64.dmg", "browser_download_url": "https://dl/a"},
                {"name": "roto"}
            ]
        });
        let r = parse_release(&v).unwrap();
        assert_eq!(r.tag, "vcluer-2027-01-01-00.00.00");
        assert_eq!(
            r.assets,
            [ReleaseAsset { name: "cluer-x-macos-arm64.dmg".into(), url: "https://dl/a".into() }]
        );
        assert_eq!(parse_release(&json!({"html_url": "x"})), None);
        assert_eq!(parse_release(&json!({"tag_name": "t"})).unwrap().assets.len(), 0);
        assert_eq!(GithubReleases::default().repo, REPO);
        assert!(["open", "explorer", "xdg-open"].contains(&opener()));
    }

    #[tokio::test]
    async fn asks_github_for_the_latest_release() {
        let ok =
            github(200, r#"{"tag_name":"vcluer-2027-01-01-00.00.00","html_url":"https://p","assets":[]}"#)
                .await;
        let r = GithubReleases::new(&format!("{ok}/"), "o/r").latest().await.unwrap().unwrap();
        assert_eq!(r.page, "https://p");
        let none = github(404, "{}").await;
        assert_eq!(
            GithubReleases::new(&none, "o/r").latest().await.unwrap(),
            None,
            "sin releases publicados"
        );
        let limit = github(403, "{}").await;
        assert!(
            matches!(GithubReleases::new(&limit, "o/r").latest().await, Err(AdapterError::Backend(m)) if m.contains("403"))
        );
        let junk = github(200, "no es json").await;
        assert!(GithubReleases::new(&junk, "o/r").latest().await.is_err());
        let down = GithubReleases::new("http://127.0.0.1:9", "o/r");
        assert!(down.latest().await.is_err());
        assert!(down.open("file:///etc/passwd").is_err(), "solo enlaces https");
    }
}
