//! Página "Modos": lista de modos y formulario para crear o editar uno. Aquí solo se crean
//! widgets; las reglas están en `cluer-application::use_cases::modes`.

use std::{cell::RefCell, path::Path, rc::Rc};

use cluer_application::use_cases::modes::{self, ModeDraft, Removal};
use cluer_domain::model::{Mode, ScreenshotPolicy};
use relm4::{
    ComponentSender,
    gtk::{self, prelude::*},
};

use crate::app::{AppModel, AppMsg};

#[derive(Debug, Clone)]
pub enum ModesMsg {
    Show,
    /// Abrir el formulario: un modo de la lista o uno nuevo (`None`).
    Open(Option<usize>),
    Back,
    Save(ModeDraft),
    /// Añadir un documento (borrador actual, nombre, texto).
    AddDoc(ModeDraft, String, String),
    RemoveDoc(ModeDraft, usize),
    /// No se pudo cargar el archivo elegido (el formulario no se redibuja).
    FileError(String),
    /// Borrar (propio) o restablecer (de fábrica). El primer clic pide confirmación.
    Remove,
}

fn send(sender: &ComponentSender<AppModel>, msg: ModesMsg) {
    sender.input(AppMsg::Modes(msg));
}

fn title(text: &str) -> gtk::Label {
    gtk::Label::builder().label(text).xalign(0.0).css_classes(["cluer-panel-title", "cluer-menu-gap"]).build()
}

fn hint(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .max_width_chars(1)
        .css_classes(["cluer-hint"])
        .build()
}

fn pill(label: &str) -> gtk::Button {
    gtk::Button::builder().label(label).valign(gtk::Align::Center).css_classes(["cluer-pill"]).build()
}

/// Abre el selector de archivos del sistema y añade el elegido como documento.
fn pick_file(button: &gtk::Button, sender: &ComponentSender<AppModel>, form: &Rc<Form>) {
    let parent = button.root().and_then(|r| r.downcast::<gtk::Window>().ok());
    let chooser = gtk::FileChooserNative::new(
        Some("Cargar documento de contexto"),
        parent.as_ref(),
        gtk::FileChooserAction::Open,
        Some("Cargar"),
        Some("Cancelar"),
    );
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Texto (.txt, .md)"));
    for ext in modes::DOC_FILE_EXTENSIONS {
        filter.add_suffix(ext);
    }
    chooser.add_filter(&filter);
    // GTK pide guardar una referencia mientras el diálogo está abierto; se suelta al responder.
    let keep = Rc::new(RefCell::new(Some(chooser.clone())));
    let (s, f) = (sender.clone(), form.clone());
    chooser.connect_response(move |c, response| {
        let path = (response == gtk::ResponseType::Accept).then(|| c.file().and_then(|f| f.path())).flatten();
        if let Some(path) = path {
            send(&s, load_doc(&path, f.draft()));
        }
        c.destroy();
        keep.replace(None);
    });
    chooser.show();
}

fn load_doc(path: &Path, draft: ModeDraft) -> ModesMsg {
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let loaded = std::fs::read(path)
        .map_err(|e| format!("No se pudo leer {file_name:?}: {e}"))
        .and_then(|bytes| modes::doc_from_file(&file_name, &bytes));
    match loaded {
        Ok((name, text)) => ModesMsg::AddDoc(draft, name, text),
        Err(e) => ModesMsg::FileError(e),
    }
}

fn clear(b: &gtk::Box) {
    while let Some(child) = b.first_child() {
        b.remove(&child);
    }
}

/// Caja de texto de varias líneas con scroll propio.
fn text_area(text: &str, height: i32) -> (gtk::ScrolledWindow, gtk::TextView) {
    let view = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .top_margin(6)
        .bottom_margin(6)
        .left_margin(8)
        .right_margin(8)
        .css_classes(["cluer-text"])
        .build();
    view.buffer().set_text(text);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(height)
        .max_content_height(height)
        .css_classes(["cluer-text-scroll"])
        .child(&view)
        .build();
    (scroll, view)
}

fn text_of(view: &gtk::TextView) -> String {
    let b = view.buffer();
    b.text(&b.start_iter(), &b.end_iter(), false).to_string()
}

/// Lista de modos con "Editar" y "+ Nuevo modo".
pub(crate) fn fill_list(into: &gtk::Box, all: &[Mode], selected: usize, sender: &ComponentSender<AppModel>) {
    clear(into);
    for (i, m) in all.iter().enumerate() {
        let row = gtk::Button::builder().css_classes(["cluer-history-row"]).build();
        let line = gtk::Box::builder().spacing(10).build();
        let mut name = m.name.clone();
        if i == selected {
            name.push_str("  ·  en uso");
        }
        line.append(&gtk::Label::builder().label(&name).xalign(0.0).hexpand(true).build());
        let origin = match modes::removal(Some(m)) {
            Removal::Delete => "propio",
            Removal::Reset => "de fábrica · cambiado",
            Removal::None => "de fábrica",
        };
        line.append(&gtk::Label::builder().label(origin).css_classes(["cluer-hint"]).build());
        row.set_child(Some(&line));
        let s = sender.clone();
        row.connect_clicked(move |_| send(&s, ModesMsg::Open(Some(i))));
        into.append(&row);
    }
    let new = pill("+ Nuevo modo");
    new.set_halign(gtk::Align::Start);
    let s = sender.clone();
    new.connect_clicked(move |_| send(&s, ModesMsg::Open(None)));
    into.append(&new);
    into.append(&hint(
        "Cada modo le da al asistente unas instrucciones y documentos de contexto (tu CV, el producto, \
         la agenda…). Se guardan en modes.toml, junto a la configuración.",
    ));
}

/// Campos del formulario, para leer el borrador al pulsar un botón.
struct Form {
    name: gtk::Entry,
    prompt: gtk::TextView,
    shot: gtk::DropDown,
    auto: gtk::CheckButton,
    docs: Vec<(String, String)>,
}

impl Form {
    fn draft(&self) -> ModeDraft {
        let idx = usize::try_from(self.shot.selected()).unwrap_or(1);
        ModeDraft {
            name: self.name.text().to_string(),
            system_prompt: text_of(&self.prompt),
            docs: self.docs.clone(),
            auto_suggest: self.auto.is_active(),
            screenshot: modes::SCREENSHOT_CHOICES.get(idx).copied().unwrap_or(ScreenshotPolicy::OnAsk),
        }
    }
}

/// Documentos ya añadidos, con "Quitar".
fn docs_list(into: &gtk::Box, form: &Rc<Form>, sender: &ComponentSender<AppModel>) {
    if form.docs.is_empty() {
        into.append(&hint("Sin documentos."));
    }
    for (i, (name, text)) in form.docs.iter().enumerate() {
        let row = gtk::Box::builder().spacing(10).css_classes(["cluer-shortcut-row"]).build();
        row.append(&gtk::Label::builder().label(name).xalign(0.0).hexpand(true).build());
        row.append(&gtk::Label::builder().label(modes::doc_size(text)).css_classes(["cluer-hint"]).build());
        let remove = pill("Quitar");
        let (s, f) = (sender.clone(), form.clone());
        remove.connect_clicked(move |_| send(&s, ModesMsg::RemoveDoc(f.draft(), i)));
        row.append(&remove);
        into.append(&row);
    }
}

/// Formulario de un modo. `current` = el modo guardado que se edita (`None` = nuevo).
pub(crate) fn fill_form(
    into: &gtk::Box,
    draft: &ModeDraft,
    current: Option<&Mode>,
    confirm_remove: bool,
    sender: &ComponentSender<AppModel>,
) {
    clear(into);
    let bar = gtk::Box::builder().spacing(6).css_classes(["cluer-subbar"]).build();
    let back = pill("← Atrás");
    let s = sender.clone();
    back.connect_clicked(move |_| send(&s, ModesMsg::Back));
    bar.append(&back);
    bar.append(
        &gtk::Label::builder()
            .label(if current.is_some() { "Editar modo" } else { "Modo nuevo" })
            .hexpand(true)
            .build(),
    );
    into.append(&bar);

    into.append(&title("NOMBRE"));
    let name = gtk::Entry::builder()
        .text(&draft.name)
        .placeholder_text("Entrevista, Clase, Soporte…")
        .css_classes(["cluer-field-entry"])
        .build();
    into.append(&name);
    into.append(&title("INSTRUCCIONES PARA EL ASISTENTE"));
    let (prompt_box, prompt) = text_area(&draft.system_prompt, 110);
    into.append(&prompt_box);

    into.append(&title("COMPORTAMIENTO"));
    let labels: Vec<&str> = modes::SCREENSHOT_CHOICES.iter().map(|p| modes::screenshot_label(*p)).collect();
    let shot = gtk::DropDown::from_strings(&labels);
    shot.add_css_class("cluer-field-entry");
    let pos = modes::SCREENSHOT_CHOICES.iter().position(|p| *p == draft.screenshot).unwrap_or(1);
    shot.set_selected(u32::try_from(pos).unwrap_or(1));
    let shot_row = gtk::Box::builder().spacing(10).build();
    shot_row.append(
        &gtk::Label::builder()
            .label("Captura de pantalla")
            .xalign(0.0)
            .hexpand(true)
            .css_classes(["cluer-field"])
            .build(),
    );
    shot_row.append(&shot);
    into.append(&shot_row);
    let auto = gtk::CheckButton::with_label("Sugerir qué decir cuando la otra persona hace una pregunta");
    auto.set_active(draft.auto_suggest);
    into.append(&auto);

    let form = Rc::new(Form { name, prompt, shot, auto, docs: draft.docs.clone() });
    into.append(&title("DOCUMENTOS DE CONTEXTO"));
    docs_list(into, &form, sender);
    let doc_name = gtk::Entry::builder()
        .placeholder_text("Nombre del documento (p. ej. CV)")
        .css_classes(["cluer-field-entry"])
        .build();
    into.append(&doc_name);
    let (doc_box, doc_text) = text_area("", 80);
    into.append(&doc_box);
    let buttons = gtk::Box::builder().spacing(6).build();
    let add = pill("Añadir documento");
    let (s, f) = (sender.clone(), form.clone());
    add.connect_clicked(move |_| {
        send(&s, ModesMsg::AddDoc(f.draft(), doc_name.text().to_string(), text_of(&doc_text)));
    });
    buttons.append(&add);
    let load = pill("Cargar archivo…");
    let (s, f) = (sender.clone(), form.clone());
    load.connect_clicked(move |b| pick_file(b, &s, &f));
    buttons.append(&load);
    into.append(&buttons);
    into.append(&hint(
        "Pega el texto o carga un .txt / .md. Va entero en cada pregunta: cuanto más corto, más rápido y barato.",
    ));

    let actions = gtk::Box::builder().spacing(6).css_classes(["cluer-menu-gap"]).build();
    let save = pill("Guardar");
    save.add_css_class("cluer-primary");
    let (s, f) = (sender.clone(), form.clone());
    save.connect_clicked(move |_| send(&s, ModesMsg::Save(f.draft())));
    actions.append(&save);
    let removal = modes::removal(current);
    let label = match (removal, confirm_remove) {
        (Removal::Delete, false) => Some("Borrar modo"),
        (Removal::Reset, false) => Some("Restablecer el original"),
        (Removal::Delete | Removal::Reset, true) => Some("¿Seguro? Pulsa otra vez"),
        (Removal::None, _) => None,
    };
    if let Some(label) = label {
        let remove = pill(label);
        if confirm_remove {
            remove.add_css_class("cluer-danger");
        }
        let s = sender.clone();
        remove.connect_clicked(move |_| send(&s, ModesMsg::Remove));
        actions.append(&remove);
    }
    into.append(&actions);
}
