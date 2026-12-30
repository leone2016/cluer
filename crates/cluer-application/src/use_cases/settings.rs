//! Ayudas para la pantalla de ajustes: listas de proveedores e idiomas escritos a mano.

use cluer_domain::ports::{LocalModelInfo, ProviderInfo, SavedModel};

/// Añade un modelo a la lista si no estaba. Devuelve `false` si ya estaba.
pub fn add_model(list: &mut Vec<SavedModel>, m: SavedModel) -> bool {
    if list.contains(&m) {
        return false;
    }
    list.push(m);
    true
}

/// Quita un modelo. Si era el predeterminado, el nuevo es el primero que quede (o ninguno).
pub fn remove_model(
    list: &mut Vec<SavedModel>,
    idx: usize,
    default: Option<&SavedModel>,
) -> Option<Option<SavedModel>> {
    if idx >= list.len() {
        return None;
    }
    let removed = list.remove(idx);
    let was_default = default == Some(&removed);
    Some(if was_default { list.first().cloned() } else { default.cloned() })
}

/// Lista inicial para quien ya tenía un predeterminado antes de existir la lista.
pub fn seed(list: &mut Vec<SavedModel>, current: Option<SavedModel>) {
    if list.is_empty()
        && let Some(m) = current
    {
        list.push(m);
    }
}

/// Texto de una fila: «`DeepSeek` · `deepseek-flash`».
pub fn model_label(providers: &[ProviderInfo], m: &SavedModel) -> String {
    let name = providers.iter().find(|p| p.id == m.provider).map_or(m.provider.as_str(), |p| p.name);
    format!("{name} · {}", m.model)
}

/// "es, EN pt,es" → `["es", "en", "pt"]` (sin repetidos ni vacíos, en minúsculas).
pub fn parse_languages(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for code in text.split([',', ' ', ';']).map(|c| c.trim().to_lowercase()) {
        if !code.is_empty() && code.chars().all(char::is_alphabetic) && !out.contains(&code) {
            out.push(code);
        }
    }
    out
}

pub fn format_languages(codes: &[String]) -> String {
    codes.join(", ")
}

/// Proveedores que se pueden elegir (los no disponibles todavía no se muestran).
pub fn selectable(list: Vec<ProviderInfo>) -> Vec<ProviderInfo> {
    list.into_iter().filter(|p| p.available).collect()
}

/// Posición del proveedor en la lista; si no está, el primero.
pub fn position(list: &[ProviderInfo], id: Option<&str>) -> usize {
    id.and_then(|id| list.iter().position(|p| p.id == id)).unwrap_or(0)
}

/// Modelo escrito a mano: vacío = el recomendado del proveedor.
pub fn model_choice(text: &str) -> Option<String> {
    let t = text.trim();
    (!t.is_empty()).then(|| t.to_owned())
}

/// Id del proveedor de transcripción local (`cluer-stt::local`).
pub const LOCAL_STT: &str = "local";

/// Qué se puede hacer con un modelo local en Ajustes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalAction {
    /// No está: botón «Descargar» (desactivado si ya se descarga otro).
    Download { enabled: bool },
    /// Descargando: porcentaje.
    Downloading(u8),
    /// Descargado: «Usar» (o «En uso» si es el de las sesiones) y «Eliminar».
    Ready { in_use: bool },
}

/// Fila de la sección «Modelos en este equipo».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalModelRow {
    pub id: String,
    /// «Parakeet v3 · 670 MB».
    pub title: String,
    pub description: String,
    pub action: LocalAction,
}

/// Filas para la lista de modelos locales. `downloading`: modelo en descarga y su avance (0..1);
/// `default`: el modelo de transcripción predeterminado.
pub fn local_model_rows(
    models: &[LocalModelInfo],
    downloading: Option<(&str, f32)>,
    default: Option<&SavedModel>,
) -> Vec<LocalModelRow> {
    models
        .iter()
        .map(|m| {
            let action = match downloading {
                Some((id, progress)) if id == m.id => {
                    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0..=100")]
                    let pct = (progress.clamp(0.0, 1.0) * 100.0).floor() as u8;
                    LocalAction::Downloading(pct)
                }
                _ if m.installed => LocalAction::Ready {
                    in_use: default.is_some_and(|d| d.provider == LOCAL_STT && d.model == m.id),
                },
                _ => LocalAction::Download { enabled: downloading.is_none() },
            };
            LocalModelRow {
                id: m.id.clone(),
                title: format!("{} · {}", m.name, size_text(m.size_mb)),
                description: m.description.clone(),
                action,
            }
        })
        .collect()
}

/// 670 → «670 MB»; 1100 → «1,1 GB».
pub fn size_text(mb: u32) -> String {
    if mb >= 1000 {
        let tenths = (mb + 50) / 100;
        format!("{},{} GB", tenths / 10, tenths % 10)
    } else {
        format!("{mb} MB")
    }
}

/// El modelo local como entrada de la lista de transcripción.
pub fn local_saved(id: &str) -> SavedModel {
    SavedModel { provider: LOCAL_STT.into(), model: id.into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cluer_domain::ports::ProviderKind;

    fn info(id: &'static str, available: bool) -> ProviderInfo {
        ProviderInfo { id, name: id, kind: ProviderKind::Cloud, needs_api_key: true, website: "", available }
    }

    #[test]
    fn languages() {
        assert_eq!(parse_languages("es, EN pt,es;;  fr1 "), ["es", "en", "pt"]);
        assert_eq!(parse_languages(" , ").len(), 0);
        assert_eq!(format_languages(&["es".into(), "en".into()]), "es, en");
    }

    fn saved(p: &str, m: &str) -> SavedModel {
        SavedModel { provider: p.into(), model: m.into() }
    }

    #[test]
    fn saved_model_list() {
        let mut list = vec![];
        seed(&mut list, Some(saved("deepseek", "flash")));
        seed(&mut list, Some(saved("otro", "x")));
        assert_eq!(list, [saved("deepseek", "flash")]);
        assert!(add_model(&mut list, saved("gemini", "lite")));
        assert!(!add_model(&mut list, saved("gemini", "lite")));
        assert!(add_model(&mut list, saved("openrouter", "auto")));

        // Quitar uno que no es el predeterminado: el predeterminado no cambia.
        let def = saved("deepseek", "flash");
        assert_eq!(remove_model(&mut list, 1, Some(&def)), Some(Some(def.clone())));
        // Quitar el predeterminado: pasa a ser el primero que quede.
        assert_eq!(remove_model(&mut list, 0, Some(&def)), Some(Some(saved("openrouter", "auto"))));
        assert_eq!(remove_model(&mut list, 0, Some(&saved("openrouter", "auto"))), Some(None));
        assert_eq!(remove_model(&mut list, 5, None), None);

        let providers = [info("deepseek", true)];
        assert_eq!(model_label(&providers, &saved("deepseek", "flash")), "deepseek · flash");
        assert_eq!(model_label(&providers, &saved("raro", "m")), "raro · m");
    }

    fn local(id: &str, installed: bool) -> LocalModelInfo {
        LocalModelInfo {
            id: id.into(),
            name: id.to_uppercase(),
            size_mb: 670,
            description: "d".into(),
            installed,
        }
    }

    #[test]
    fn local_model_rows_follow_downloads_and_the_default() {
        let models = [local("p", true), local("c", false), local("w", false)];
        let rows = local_model_rows(&models, None, Some(&local_saved("p")));
        assert_eq!(rows[0].title, "P · 670 MB");
        assert_eq!(rows[0].action, LocalAction::Ready { in_use: true });
        assert_eq!(rows[1].action, LocalAction::Download { enabled: true });

        let other = saved("soniox", "p");
        let rows = local_model_rows(&models, Some(("c", 0.379)), Some(&other));
        assert_eq!(rows[0].action, LocalAction::Ready { in_use: false });
        assert_eq!(rows[1].action, LocalAction::Downloading(37));
        assert_eq!(rows[2].action, LocalAction::Download { enabled: false }, "una descarga a la vez");
        assert_eq!(
            local_model_rows(&models, Some(("c", 7.0)), None)[1].action,
            LocalAction::Downloading(100)
        );

        assert_eq!(size_text(250), "250 MB");
        assert_eq!(size_text(1100), "1,1 GB");
        assert_eq!(size_text(1049), "1,0 GB");
        assert_eq!(local_saved("p"), saved("local", "p"));
    }

    #[test]
    fn providers_and_models() {
        let list = selectable(vec![info("a", true), info("local", false), info("b", true)]);
        assert_eq!(list.iter().map(|p| p.id).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(position(&list, Some("b")), 1);
        assert_eq!(position(&list, Some("zz")), 0);
        assert_eq!(position(&list, None), 0);
        assert_eq!(model_choice("  "), None);
        assert_eq!(model_choice(" gemini-x "), Some("gemini-x".into()));
    }
}
