use relm4::gtk::{self, gdk};

const CSS: &str = r"
window.cluer-overlay { background: transparent; }

/* Contorno punteado: solo cuando Cluer es indetectable. */
.cluer-frame {
    border: 3px dotted transparent;
    border-radius: 30px;
    padding: 5px;
}
.cluer-frame.cloaked { border-color: rgba(150, 150, 156, 0.85); }
/* Click-through: más transparente, para que se note que los clics pasan de largo. */
.cluer-frame.passthrough { opacity: 0.55; }

.cluer-bar {
    background-color: rgba(104, 104, 110, 0.94);
    border-radius: 22px;
    color: #f2f2f5;
}
.cluer-bar-top { padding: 6px 8px 6px 12px; }
.cluer-bar-bottom {
    background-color: rgba(60, 60, 64, 0.97);
    border-radius: 0 0 22px 22px;
    padding: 6px 10px;
}

entry.cluer-input {
    background: none;
    border: none;
    box-shadow: none;
    outline: none;
    color: #f2f2f5;
    caret-color: #f2f2f5;
    font-size: 17px;
    min-height: 40px;
}
entry.cluer-input > text > placeholder { color: rgba(242, 242, 245, 0.6); }

button.cluer-icon, menubutton.cluer-icon > button {
    background: none;
    border: none;
    box-shadow: none;
    border-radius: 12px;
    padding: 7px;
    min-width: 0;
    min-height: 0;
    color: #f2f2f5;
}
button.cluer-icon:hover, menubutton.cluer-icon > button:hover { background-color: rgba(255, 255, 255, 0.14); }
button.cluer-icon.active { background-color: rgba(255, 255, 255, 0.20); }
button.cluer-icon.live { background-color: rgba(229, 72, 77, 0.90); }
button.cluer-send {
    background-color: rgba(255, 255, 255, 0.18);
    border-radius: 10px;
    padding: 6px 10px;
}

button.cluer-pill, button.cluer-view {
    background: none;
    background-color: rgba(255, 255, 255, 0.10);
    border: none;
    box-shadow: none;
    border-radius: 12px;
    padding: 5px 12px;
    color: #f2f2f5;
    font-weight: 600;
}
button.cluer-pill:hover, button.cluer-view:hover { background-color: rgba(255, 255, 255, 0.18); }
button.cluer-view { background-color: transparent; padding: 3px 4px 3px 10px; }
button.cluer-view.active { background-color: rgba(255, 255, 255, 0.14); }
button.cluer-pill.active { background-color: rgba(255, 255, 255, 0.28); }
/* Segunda barra del historial: fija arriba de la página, separada del contenido. */
.cluer-subbar { padding-bottom: 8px; border-bottom: 1px solid rgba(255, 255, 255, 0.08); }
.cluer-shortcut-head { color: rgba(242, 242, 245, 0.5); font-size: 12px; padding: 0 6px 6px 36px; border-bottom: 1px solid rgba(255, 255, 255, 0.08); }
.cluer-shortcut-row { padding: 5px 6px; border-bottom: 1px solid rgba(255, 255, 255, 0.06); }
button.cluer-keys { background: none; border: none; box-shadow: none; padding: 3px 4px; min-height: 0; border-radius: 9px; }
button.cluer-keys:hover { background-color: rgba(255, 255, 255, 0.08); }
button.cluer-keys.editing { background-color: rgba(255, 255, 255, 0.16); }
label.cluer-key { background-color: rgba(255, 255, 255, 0.10); border-radius: 6px; padding: 2px 8px; min-width: 12px; font-size: 13px; }
button.cluer-keys.cluer-danger label.cluer-key { color: rgb(255, 138, 138); }
label.cluer-keys-text { color: rgba(242, 242, 245, 0.75); padding: 2px 6px; font-size: 13px; }
button.cluer-reset:disabled { opacity: 0.3; }
textview.cluer-text, textview.cluer-text > text { background-color: transparent; color: #f2f2f5; }
scrolledwindow.cluer-text-scroll { background-color: rgba(255, 255, 255, 0.10); border-radius: 9px; }
label.cluer-hint { color: rgba(242, 242, 245, 0.5); font-size: 12px; margin-top: 10px; }
.cluer-view-arrow {
    background-color: rgba(255, 255, 255, 0.16);
    border-radius: 9px;
    padding: 6px;
}
.cluer-key {
    background-color: rgba(255, 255, 255, 0.14);
    border-radius: 5px;
    padding: 0 6px;
    font-size: 12px;
}
separator.cluer-sep {
    background-color: rgba(255, 255, 255, 0.28);
    min-width: 1px;
    margin: 8px 6px;
}

popover.cluer-menu > contents {
    background-color: rgba(40, 40, 44, 0.98);
    color: #f2f2f5;
    border-radius: 14px;
    padding: 10px;
}
button.cluer-menu-item {
    background: none;
    border: none;
    box-shadow: none;
    border-radius: 8px;
    padding: 6px 10px;
    color: #f2f2f5;
}
button.cluer-menu-item:hover { background-color: rgba(255, 255, 255, 0.12); }
.cluer-menu-gap { margin-top: 8px; }
.cluer-perm-row {
    background-color: rgba(255, 255, 255, 0.06);
    border-radius: 12px;
    padding: 10px 12px;
}
.cluer-perm-title { font-weight: 700; }
/* Filas del historial: son botones, sin el fondo claro que GTK da a todo botón. */
button.cluer-history-row {
    background-image: none;
    background-color: rgba(255, 255, 255, 0.06);
    border: none;
    border-radius: 12px;
    box-shadow: none;
    text-shadow: none;
    color: #f2f2f5;
    padding: 10px 12px;
}
button.cluer-history-row:hover { background-color: rgba(255, 255, 255, 0.12); }
button.cluer-history-row:active { background-color: rgba(255, 255, 255, 0.18); }
button.cluer-pill.cluer-danger { background-color: rgba(255, 99, 88, 0.35); }
.cluer-ok { color: #8fe3a8; font-size: 12px; }
.cluer-bad { color: #ff9b8f; font-size: 12px; }
.cluer-warn { color: #ffd27a; font-size: 12px; }
.cluer-field { font-size: 13px; color: #d0d0d8; }
entry.cluer-field-entry, dropdown.cluer-field-entry > button {
    background: none;
    background-color: rgba(255, 255, 255, 0.10);
    border: none;
    box-shadow: none;
    border-radius: 9px;
    color: #f2f2f5;
    min-height: 30px;
}
button.cluer-primary { background-color: rgba(124, 196, 255, 0.35); }
tooltip {
    background-color: rgba(10, 10, 12, 0.96);
    color: #ffffff;
    border-radius: 9px;
    font-weight: 600;
}

.cluer-content {
    background-color: rgba(74, 74, 80, 0.96);
    padding: 14px 18px 10px 18px;
    color: #f2f2f2;
}
.cluer-panel-title { font-size: 11px; font-weight: 700; letter-spacing: 1px; color: #b4b4be; }
.cluer-level { font-family: monospace; font-size: 11px; color: #b4b4be; }
.cluer-bubble {
    background-color: rgba(255, 255, 255, 0.20);
    border-radius: 18px;
    padding: 9px 16px;
    font-size: 15px;
    font-weight: 600;
    color: #ffffff;
}
.cluer-tag { font-size: 12px; color: #d0d0d8; }
.cluer-muted { color: #b4b4be; font-style: italic; }
.cluer-answer { font-size: 14px; color: #f4f4f6; }
.cluer-code-box {
    background-color: rgba(30, 30, 34, 0.96);
    border-radius: 16px;
    padding: 10px 14px 12px 14px;
}
.cluer-code-lang { font-size: 11px; color: #8a8a96; }
.cluer-code { font-family: monospace; font-size: 13px; color: #e8e8ee; }
button.cluer-copy { padding: 4px; }
.cluer-transcript { font-size: 13px; }
/* Capturas: miniatura en el chat/historial y visor grande. */
picture.cluer-thumb { border-radius: 4px; border: 1px solid rgba(255, 255, 255, 0.14); }
/* Transcripción como chat: Ellos a la izquierda, Yo a la derecha. */
.cluer-tname { font-size: 11px; font-weight: 700; margin: 0 6px; }
.cluer-tname.them { color: #ffb86b; }
.cluer-tname.me { color: #7cc4ff; }
.cluer-tbubble { font-size: 13px; padding: 7px 11px; border-radius: 14px; color: #f2f2f5; }
.cluer-tbubble.them { background-color: rgba(255, 255, 255, 0.10); border-bottom-left-radius: 4px; }
.cluer-tbubble.me { background-color: rgba(124, 196, 255, 0.24); border-bottom-right-radius: 4px; }
.cluer-tbubble.partial { color: #b4b4be; font-style: italic; }
.cluer-notice { font-size: 12px; color: #ffb4a9; }
.cluer-status { font-size: 11px; color: #a0a0aa; }
button.cluer-update { font-size: 11px; font-weight: 600; padding: 2px 10px; min-height: 0; border-radius: 999px;
  background: #3b82f6; color: #ffffff; border: none; box-shadow: none; }
button.cluer-update:hover { background: #2563eb; }
window.cluer-welcome { background-color: rgb(46, 46, 52); color: #f2f2f2; }
.cluer-welcome-page { padding: 28px 32px; }
.cluer-welcome-title { font-size: 22px; font-weight: 700; color: #ffffff; }
.cluer-welcome-text { font-size: 13px; color: #e6e6ea; }
button.cluer-pill.cluer-quiet { background-color: transparent; color: #c8c8d0; }
scrolledwindow.cluer-scroll { background: transparent; }
";

/// Tooltips invisibles: GTK los dibuja en una ventana aparte, que no hereda la exclusión de
/// capturas, así que en modo indetectable se verían al compartir pantalla.
const NO_TOOLTIPS: &str =
    "tooltip, tooltip * { opacity: 0; } tooltip { margin: 0; padding: 0; box-shadow: none; }";

thread_local! {
    static TOOLTIPS_OFF: std::cell::RefCell<Option<gtk::CssProvider>> = const { std::cell::RefCell::new(None) };
}

/// Oculta (`true`) o vuelve a mostrar los tooltips de toda la app.
pub(crate) fn hide_tooltips(hide: bool) {
    let Some(display) = gdk::Display::default() else { return };
    TOOLTIPS_OFF.with(|slot| {
        let mut slot = slot.borrow_mut();
        match (hide, slot.take()) {
            (true, None) => {
                let provider = gtk::CssProvider::new();
                #[allow(deprecated)]
                provider.load_from_data(NO_TOOLTIPS);
                // Por encima de la hoja de Cluer, para que gane a `tooltip { … }`.
                gtk::style_context_add_provider_for_display(
                    &display,
                    &provider,
                    gtk::STYLE_PROVIDER_PRIORITY_USER,
                );
                *slot = Some(provider);
            }
            (false, Some(provider)) => gtk::style_context_remove_provider_for_display(&display, &provider),
            (true, kept @ Some(_)) => *slot = kept,
            (false, None) => {}
        }
    });
}

pub(crate) fn install() {
    let provider = gtk::CssProvider::new();
    #[allow(deprecated)]
    provider.load_from_data(CSS);
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
