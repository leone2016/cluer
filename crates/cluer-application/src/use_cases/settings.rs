//! Ayudas para la pantalla de ajustes: listas de proveedores e idiomas escritos a mano.

use cluer_domain::ports::{ProviderInfo, SavedModel};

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
        assert!(parse_languages(" , ").is_empty());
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
