//! Filtro de eco: si no se usan auriculares, el micrófono ("Yo") oye lo que suena por los
//! altavoces ("Ellos") y el STT lo transcribe dos veces. Una frase de "Yo" casi igual a una
//! reciente de "Ellos" se considera eco y se descarta.

/// Fracción mínima de palabras compartidas (sobre la frase más corta) para considerarla eco.
const MIN_OVERLAP: f32 = 0.6;

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

/// `true` si `a` y `b` dicen prácticamente lo mismo (orden y puntuación aparte).
pub(crate) fn is_echo(a: &str, b: &str) -> bool {
    let (wa, mut wb) = (words(a), words(b));
    let shortest = wa.len().min(wb.len());
    if shortest == 0 {
        return false;
    }
    let mut common = 0usize;
    for w in &wa {
        if let Some(pos) = wb.iter().position(|x| x == w) {
            wb.swap_remove(pos);
            common += 1;
        }
    }
    #[allow(clippy::cast_precision_loss)] // recuentos de palabras: muy por debajo de 2^24
    let overlap = common as f32 / shortest as f32;
    overlap >= MIN_OVERLAP
}

#[cfg(test)]
mod tests {
    use super::is_echo;

    #[test]
    fn same_phrase_with_small_differences_is_echo() {
        assert!(is_echo(
            "¿Te acuerdas de Yuri? Lo vimos en el FlutterConf LATAM de Cancún.",
            "¿Te acuerdas de Yuri? Lo vimos en el FlutterCon Flattan de Cancún."
        ));
        assert!(is_echo("Todo bien.", "¿Todo bien?"));
        assert!(is_echo("Sí.", "sí"));
        assert!(is_echo(
            "Y nos dijeron que ese era el último",
            "Y nos dijeron que ese era el último, la última conferencia"
        ));
    }

    #[test]
    fn different_phrases_are_not_echo() {
        assert!(!is_echo("Perfecto, te escucho", "¿Cuál es tu experiencia con Rust?"));
        assert!(!is_echo("", "hola"));
        assert!(!is_echo("bien bien bien", "bien no sé"));
    }
}
