use relm4::gtk::{self, gdk};

const CSS: &str = r#"
window.cluer-overlay { background: transparent; }
.cluer-panel {
    background-color: rgba(18, 18, 22, 0.82);
    border-radius: 14px;
    padding: 12px;
    color: #f2f2f2;
}
.cluer-status { font-family: monospace; font-size: 11px; color: #b9b9c3; }
.cluer-level { font-family: monospace; }
"#;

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
