//! Markdown mínimo de las respuestas → bloques para GTK: texto en Pango markup y bloques de
//! código aparte (se dibujan en un recuadro con números de línea y botón de copiar).
//! Tolera respuestas a medias: un bloque de código sin cerrar se muestra igual (streaming).

use relm4::gtk::glib;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Block {
    /// Pango markup ya escapado.
    Text(String),
    Code {
        lang: String,
        code: String,
    },
}

/// Divide la respuesta en párrafos de texto y bloques de código.
pub(crate) fn parse(md: &str) -> Vec<Block> {
    let mut blocks = vec![];
    let mut text: Vec<String> = vec![];
    let mut code: Option<(String, Vec<&str>)> = None;
    for line in md.lines() {
        let fence = line.trim_start().strip_prefix("```");
        match (&mut code, fence) {
            (None, Some(lang)) => {
                flush_text(&mut text, &mut blocks);
                code = Some((lang.trim().to_owned(), vec![]));
            }
            (Some(_), Some(_)) => {
                if let Some((lang, lines)) = code.take() {
                    blocks.push(Block::Code { lang, code: lines.join("\n") });
                }
            }
            (Some((_, lines)), None) => lines.push(line),
            (None, None) => text.push(line_markup(line)),
        }
    }
    flush_text(&mut text, &mut blocks);
    if let Some((lang, lines)) = code {
        blocks.push(Block::Code { lang, code: lines.join("\n") });
    }
    blocks
}

fn flush_text(text: &mut Vec<String>, blocks: &mut Vec<Block>) {
    let joined = text.join("\n");
    let trimmed = joined.trim_matches('\n');
    if !trimmed.is_empty() {
        blocks.push(Block::Text(trimmed.to_owned()));
    }
    text.clear();
}

/// Una línea de texto: títulos, viñetas y estilos en línea.
fn line_markup(line: &str) -> String {
    let trimmed = line.trim_start();
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    if (1..=6).contains(&hashes)
        && let Some(title) = trimmed.get(hashes..).and_then(|t| t.strip_prefix(' '))
    {
        return format!("<b>{}</b>", inline(title));
    }
    for bullet in ["- ", "* ", "+ "] {
        if let Some(rest) = trimmed.strip_prefix(bullet) {
            let indent = " ".repeat(line.len() - trimmed.len());
            // Casillas de tareas (las acciones del resumen de la sesión).
            let (mark, rest) = match rest.get(..4) {
                Some("[ ] ") => ("☐", rest.get(4..).unwrap_or_default()),
                Some("[x] " | "[X] ") => ("☑", rest.get(4..).unwrap_or_default()),
                _ => ("•", rest),
            };
            return format!("{indent}{mark} {}", inline(rest));
        }
    }
    inline(line)
}

/// `**negrita**`, `*cursiva*` / `_cursiva_` y `` `código` `` → Pango.
pub(crate) fn inline(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        let Some((pos, marker)) = next_marker(rest) else {
            out.push_str(&glib::markup_escape_text(rest));
            break;
        };
        let (before, after) = rest.split_at(pos);
        out.push_str(&glib::markup_escape_text(before));
        let body_start = after.get(marker.len()..).unwrap_or_default();
        let body = body_start.find(marker).and_then(|end| body_start.get(..end).map(|b| (end, b)));
        match body {
            Some((end, body)) if is_styled(marker, body) => {
                let (open, inner, close) = match marker {
                    "`" => (
                        "<tt><span background=\"#ffffff1f\">",
                        glib::markup_escape_text(body).to_string(),
                        "</span></tt>",
                    ),
                    "**" => ("<b>", inline(body), "</b>"),
                    _ => ("<i>", inline(body), "</i>"),
                };
                out.push_str(open);
                out.push_str(&inner);
                out.push_str(close);
                rest = body_start.get(end + marker.len()..).unwrap_or_default();
            }
            _ => {
                out.push_str(&glib::markup_escape_text(marker));
                rest = body_start;
            }
        }
    }
    out
}

/// Como en markdown: el texto con estilo no puede estar vacío ni empezar o terminar en espacio
/// (salvo el código), así `2 * 3` no se vuelve cursiva.
fn is_styled(marker: &str, body: &str) -> bool {
    !body.is_empty() && (marker == "`" || body.trim() == body)
}

/// Primer marcador de estilo en el texto (el más largo gana si empiezan igual).
fn next_marker(s: &str) -> Option<(usize, &'static str)> {
    ["`", "**", "*", "_"]
        .into_iter()
        .filter_map(|m| s.find(m).map(|p| (p, m)))
        .min_by_key(|(p, m)| (*p, usize::MAX - m.len()))
        .filter(|(p, m)| *m != "_" || word_edge(s, *p))
}

/// `_` solo marca cursiva al inicio de palabra (no en `snake_case`).
fn word_edge(s: &str, pos: usize) -> bool {
    pos == 0 || s.get(..pos).and_then(|b| b.chars().last()).is_some_and(char::is_whitespace)
}

/// Código con números de línea en gris, en Pango markup.
pub(crate) fn numbered_code(code: &str) -> String {
    let lines: Vec<&str> = code.split('\n').collect();
    let width = lines.len().to_string().len();
    lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            format!("<span foreground=\"#6e6e78\">{:>width$}</span>  {}", i + 1, glib::markup_escape_text(l))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_text_and_code() {
        let md = "Hola **mundo**\n\n```rust\nfn a() {}\nlet x = 1 < 2;\n```\nFin";
        let b = parse(md);
        assert_eq!(b.len(), 3);
        assert_eq!(b[0], Block::Text("Hola <b>mundo</b>".into()));
        assert_eq!(b[1], Block::Code { lang: "rust".into(), code: "fn a() {}\nlet x = 1 < 2;".into() });
        assert_eq!(b[2], Block::Text("Fin".into()));
    }

    #[test]
    fn unclosed_code_while_streaming() {
        let b = parse("Mira:\n```py\nprint(1)");
        assert_eq!(b[1], Block::Code { lang: "py".into(), code: "print(1)".into() });
    }

    #[test]
    fn headings_bullets_and_inline() {
        assert_eq!(line_markup("## Título"), "<b>Título</b>");
        assert_eq!(line_markup("  - uno"), "  • uno");
        assert_eq!(line_markup("#nohash"), "#nohash");
        assert_eq!(line_markup("- [ ] Ana: enviar propuesta"), "☐ Ana: enviar propuesta");
        assert_eq!(line_markup("  - [x] hecho"), "  ☑ hecho");
        assert_eq!(line_markup("- [?] raro"), "• [?] raro");
        assert!(inline("usa `a<b>`").contains("<tt><span background=\"#ffffff1f\">a&lt;b&gt;</span></tt>"));
        assert_eq!(inline("*it* y _it_"), "<i>it</i> y <i>it</i>");
        assert_eq!(inline("snake_case_name"), "snake_case_name");
        assert_eq!(inline("2 * 3 & **"), "2 * 3 &amp; **");
        assert_eq!(inline("**a *b* c**"), "<b>a <i>b</i> c</b>");
    }

    #[test]
    fn numbers_code_lines() {
        let m = numbered_code("a\nb<c");
        assert!(m.starts_with("<span foreground=\"#6e6e78\">1</span>  a"));
        assert!(m.ends_with("2</span>  b&lt;c"));
    }
}
