//! Página "Ajustes": por familia (asistente y transcripción) una lista de modelos guardados
//! con su predeterminado, un formulario "+ Añadir modelo" (proveedor, API key y modelos
//! buscados en la web) y el saldo o consumo de cada proveedor.

use cluer_application::use_cases::settings::{LocalAction, LocalModelRow};
use cluer_domain::{model::Secret, ports::ModelInfo};
use relm4::{
    ComponentSender,
    gtk::{self, prelude::*},
};

use crate::{
    app::{AppModel, AppMsg},
    welcome_view::WelcomeMsg,
};

/// A qué familia de proveedores se refiere un control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Llm,
    Stt,
}

/// Acciones de la página de ajustes.
#[derive(Debug)]
pub enum SettingsMsg {
    OpenForm(Family),
    CloseForm(Family),
    /// Proveedor elegido en el formulario.
    Provider(Family, u32),
    SaveKey(Family, Secret),
    DeleteKey(Family),
    FetchModels(Family),
    /// Resultado de buscar modelos, o el error ya en texto.
    ModelsFound(Family, Result<Vec<ModelInfo>, String>),
    /// Añadir el modelo elegido en la lista o, si se escribió, el escrito.
    AddModel {
        family: Family,
        picked: u32,
        typed: String,
    },
    SetDefault(Family, usize),
    Remove(Family, usize),
    FetchAccounts(Family),
    /// Saldo de un proveedor: nombre y líneas, o el error.
    AccountFound(Family, String, Result<Vec<String>, String>),
    SaveLanguages(String),
    /// Guardar o no las capturas en el historial.
    SaveCaptures(bool),
    /// Modelos locales de transcripción: descargar, avance, fin, usar y borrar.
    LocalDownload(String),
    LocalProgress(String, f32),
    LocalDone(String, Result<(), String>),
    LocalUse(String),
    LocalRemove(String),
}

/// Controles de una familia.
#[derive(Debug)]
pub(crate) struct FamilyWidgets {
    pub(crate) saved: gtk::Box,
    pub(crate) add: gtk::Button,
    pub(crate) form: gtk::Box,
    pub(crate) provider: gtk::DropDown,
    pub(crate) providers: gtk::StringList,
    pub(crate) key_state: gtk::Label,
    pub(crate) search: gtk::Button,
    pub(crate) models: gtk::DropDown,
    pub(crate) model_names: gtk::StringList,
    pub(crate) form_note: gtk::Label,
    pub(crate) accounts: gtk::Box,
    /// Versión de la familia ya dibujada.
    pub(crate) drawn: u64,
}

#[derive(Debug)]
pub(crate) struct SettingsWidgets {
    pub(crate) welcome_back: gtk::Button,
    pub(crate) welcome_again: gtk::Box,
    pub(crate) version: gtk::Label,
    pub(crate) llm: FamilyWidgets,
    pub(crate) stt: FamilyWidgets,
    /// «Modelos en este equipo»: filas, aviso y versión dibujada.
    pub(crate) local_rows: gtk::Box,
    pub(crate) local_note: gtk::Label,
    pub(crate) local_drawn: u64,
    pub(crate) languages: gtk::Entry,
    pub(crate) save_captures: gtk::CheckButton,
    pub(crate) note: gtk::Label,
    pub(crate) location: gtk::Label,
    pub(crate) filled: u64,
}

fn send(sender: &ComponentSender<AppModel>, msg: SettingsMsg) {
    sender.input(AppMsg::Settings(msg));
}

fn section(title: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(title)
        .xalign(0.0)
        .css_classes(["cluer-panel-title", "cluer-menu-gap"])
        .build()
}

pub(crate) fn small(text: &str, class: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .max_width_chars(1)
        .hexpand(true)
        .css_classes([class])
        .build()
}

fn field(label: &str, widget: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = gtk::Box::builder().spacing(10).build();
    row.append(
        &gtk::Label::builder().label(label).xalign(0.0).width_chars(9).css_classes(["cluer-field"]).build(),
    );
    widget.set_hexpand(true);
    row.append(widget);
    row
}

fn pill(label: &str) -> gtk::Button {
    gtk::Button::builder().label(label).valign(gtk::Align::Center).css_classes(["cluer-pill"]).build()
}

fn dropdown(names: &gtk::StringList, search: bool) -> gtk::DropDown {
    let d = gtk::DropDown::builder()
        .model(names)
        .enable_search(search)
        .css_classes(["cluer-field-entry"])
        .build();
    if search {
        // Para buscar escribiendo dentro de listas largas (OpenRouter tiene cientos de modelos).
        d.set_expression(Some(gtk::PropertyExpression::new(
            gtk::StringObject::static_type(),
            None::<gtk::Expression>,
            "string",
        )));
    }
    d
}

struct FormParts {
    provider: gtk::DropDown,
    providers: gtk::StringList,
    key_state: gtk::Label,
    search: gtk::Button,
    models: gtk::DropDown,
    model_names: gtk::StringList,
    form_note: gtk::Label,
}

/// Fila de la API key: campo, "Guardar clave" y "Borrar".
fn key_row(family: Family, sender: &ComponentSender<AppModel>) -> gtk::Box {
    let key = gtk::PasswordEntry::builder()
        .placeholder_text("Pega aquí la API key")
        .show_peek_icon(true)
        .css_classes(["cluer-field-entry"])
        .build();
    let save_key = pill("Guardar clave");
    let delete_key = pill("Borrar");
    {
        let (s, k) = (sender.clone(), key.clone());
        save_key.connect_clicked(move |_| {
            // La clave pasa directo a `Secret` y el campo se vacía: no queda en la UI.
            let secret = Secret::new(k.text().as_str());
            k.set_text("");
            send(&s, SettingsMsg::SaveKey(family, secret));
        });
        let s = sender.clone();
        delete_key.connect_clicked(move |_| send(&s, SettingsMsg::DeleteKey(family)));
    }
    let row = field("API key", &key);
    row.append(&save_key);
    row.append(&delete_key);
    row
}

/// Formulario "+ Añadir modelo".
fn form(family: Family, sender: &ComponentSender<AppModel>) -> (gtk::Box, FormParts) {
    let providers = gtk::StringList::new(&[]);
    let provider = dropdown(&providers, false);
    {
        let s = sender.clone();
        provider.connect_selected_notify(move |d| send(&s, SettingsMsg::Provider(family, d.selected())));
    }
    let key_state = small("", "cluer-status");
    let search = pill("Buscar modelos");
    {
        let s = sender.clone();
        search.connect_clicked(move |_| send(&s, SettingsMsg::FetchModels(family)));
    }
    let model_names = gtk::StringList::new(&[]);
    let models = dropdown(&model_names, true);
    let typed = gtk::Entry::builder()
        .placeholder_text("o escribe el id del modelo")
        .css_classes(["cluer-field-entry"])
        .build();
    let add = pill("Añadir");
    add.add_css_class("cluer-primary");
    let cancel = pill("Cancelar");
    {
        let (s, m, t) = (sender.clone(), models.clone(), typed.clone());
        add.connect_clicked(move |_| {
            let typed = t.text().to_string();
            t.set_text("");
            send(&s, SettingsMsg::AddModel { family, picked: m.selected(), typed });
        });
        let s = sender.clone();
        cancel.connect_clicked(move |_| send(&s, SettingsMsg::CloseForm(family)));
    }
    let form_note = small("", "cluer-status");

    let b = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .css_classes(["cluer-perm-row"])
        .build();
    b.append(&field("Proveedor", &provider));
    b.append(&field("", &key_state));
    b.append(&key_row(family, sender));
    let model_row = field("Modelo", &models);
    model_row.append(&search);
    b.append(&model_row);
    b.append(&field("", &typed));
    b.append(&form_note);
    let actions = gtk::Box::builder().spacing(8).build();
    actions.append(&add);
    actions.append(&cancel);
    b.append(&actions);
    (b, FormParts { provider, providers, key_state, search, models, model_names, form_note })
}

fn family_block(into: &gtk::Box, family: Family, sender: &ComponentSender<AppModel>) -> FamilyWidgets {
    let saved = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).build();
    into.append(&saved);
    let add = pill("+ Añadir modelo");
    add.set_halign(gtk::Align::Start);
    {
        let s = sender.clone();
        add.connect_clicked(move |_| send(&s, SettingsMsg::OpenForm(family)));
    }
    into.append(&add);
    let (form, p) = form(family, sender);
    into.append(&form);

    let check = pill("Ver saldo y consumo");
    check.set_halign(gtk::Align::Start);
    {
        let s = sender.clone();
        check.connect_clicked(move |_| send(&s, SettingsMsg::FetchAccounts(family)));
    }
    let accounts = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).build();
    into.append(&check);
    into.append(&accounts);
    FamilyWidgets {
        saved,
        add,
        form,
        provider: p.provider,
        providers: p.providers,
        key_state: p.key_state,
        search: p.search,
        models: p.models,
        model_names: p.model_names,
        form_note: p.form_note,
        accounts,
        drawn: 0,
    }
}

/// Crea la página dentro de `into` y conecta sus señales.
/// Botón que manda un mensaje de la introducción.
fn welcome_button(label: &str, msg: WelcomeMsg, sender: &ComponentSender<AppModel>) -> gtk::Button {
    let b = pill(label);
    b.set_halign(gtk::Align::Start);
    let s = sender.clone();
    b.connect_clicked(move |_| s.input(AppMsg::Welcome(msg)));
    b
}

pub(crate) fn build(into: &gtk::Box, sender: &ComponentSender<AppModel>) -> SettingsWidgets {
    // Solo se ve si se llegó aquí desde la introducción.
    let welcome_back = welcome_button("← Volver a la introducción", WelcomeMsg::Resume, sender);
    welcome_back.add_css_class("cluer-primary");
    into.append(&welcome_back);
    into.append(&section("ASISTENTE"));
    let llm = family_block(into, Family::Llm, sender);

    into.append(&section("TRANSCRIPCIÓN"));
    let stt = family_block(into, Family::Stt, sender);
    into.append(&section("MODELOS EN ESTE EQUIPO"));
    into.append(&small(
        "Transcriben sin internet ni API key. Cluer no trae ninguno: se descargan una vez desde \
         Hugging Face (o se copian de otra app que ya los tenga) y se comprueba cada archivo.",
        "cluer-status",
    ));
    let local_rows = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).build();
    into.append(&local_rows);
    let local_note = small("", "cluer-status");
    into.append(&local_note);
    let languages =
        gtk::Entry::builder().placeholder_text("es, en").css_classes(["cluer-field-entry"]).build();
    let save = pill("Guardar idiomas");
    let row = field("Idiomas", &languages);
    row.append(&save);
    into.append(&row);
    {
        let (s, l) = (sender.clone(), languages.clone());
        save.connect_clicked(move |_| send(&s, SettingsMsg::SaveLanguages(l.text().to_string())));
    }
    into.append(&section("HISTORIAL"));
    let save_captures = gtk::CheckButton::builder()
        .label("Guardar las capturas de pantalla en el historial (WebP, solo en este equipo)")
        .css_classes(["cluer-field"])
        .build();
    {
        let s = sender.clone();
        save_captures.connect_toggled(move |c| send(&s, SettingsMsg::SaveCaptures(c.is_active())));
    }
    into.append(&save_captures);
    into.append(&small(
        "Se ven en miniatura en el chat y en el historial. Nunca se vuelven a mandar al asistente.",
        "cluer-status",
    ));
    let note = small("", "cluer-ok");
    into.append(&note);
    let location = small("", "cluer-status");
    into.append(&location);
    let welcome_again = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).build();
    welcome_again.append(&section("INTRODUCCIÓN"));
    welcome_again.append(&welcome_button("Ver otra vez la introducción", WelcomeMsg::Start, sender));
    into.append(&welcome_again);
    let version = small("", "cluer-status");
    into.append(&version);
    SettingsWidgets {
        version,
        welcome_back,
        welcome_again,
        llm,
        stt,
        local_rows,
        local_note,
        local_drawn: 0,
        languages,
        save_captures,
        note,
        location,
        filled: 0,
    }
}

/// Fila de un modelo guardado: nombre, "Predeterminado"/"Usar" y quitar.
pub(crate) fn saved_row(
    label: &str,
    is_default: bool,
    family: Family,
    idx: usize,
    sender: &ComponentSender<AppModel>,
) -> gtk::Box {
    let row = gtk::Box::builder().spacing(8).css_classes(["cluer-perm-row"]).build();
    row.append(
        &gtk::Label::builder()
            .label(label)
            .xalign(0.0)
            .hexpand(true)
            .css_classes(["cluer-perm-title"])
            .build(),
    );
    if is_default {
        row.append(&gtk::Label::builder().label("● Predeterminado").css_classes(["cluer-ok"]).build());
    } else {
        let use_it = pill("Usar");
        let s = sender.clone();
        use_it.connect_clicked(move |_| send(&s, SettingsMsg::SetDefault(family, idx)));
        row.append(&use_it);
    }
    let remove = gtk::Button::builder().label("✕").css_classes(["cluer-icon", "cluer-close"]).build();
    remove.set_tooltip_text(Some("Quitar de la lista (la API key sigue guardada)"));
    let s = sender.clone();
    remove.connect_clicked(move |_| send(&s, SettingsMsg::Remove(family, idx)));
    row.append(&remove);
    row
}

/// Fila de un modelo local: nombre y tamaño, descripción y su botón (o el avance de la descarga).
pub(crate) fn local_row(row: &LocalModelRow, sender: &ComponentSender<AppModel>) -> gtk::Box {
    let b = gtk::Box::builder().spacing(10).css_classes(["cluer-perm-row"]).build();
    let text = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).hexpand(true).build();
    text.append(
        &gtk::Label::builder().label(&row.title).xalign(0.0).css_classes(["cluer-perm-title"]).build(),
    );
    text.append(&small(&row.description, "cluer-status"));
    b.append(&text);
    let button = |label: &str, msg: fn(String) -> SettingsMsg| {
        let btn = pill(label);
        let (s, id) = (sender.clone(), row.id.clone());
        btn.connect_clicked(move |_| send(&s, msg(id.clone())));
        btn
    };
    match row.action {
        LocalAction::Download { enabled } => {
            let get = button("Descargar", SettingsMsg::LocalDownload);
            get.set_sensitive(enabled);
            b.append(&get);
        }
        LocalAction::Downloading(pct) => {
            let bar = gtk::ProgressBar::builder()
                .fraction(f64::from(pct) / 100.0)
                .text(format!("{pct} %"))
                .show_text(true)
                .valign(gtk::Align::Center)
                .width_request(120)
                .build();
            b.append(&bar);
        }
        LocalAction::Ready { in_use } => {
            if in_use {
                b.append(&gtk::Label::builder().label("● En uso").css_classes(["cluer-ok"]).build());
            } else {
                b.append(&button("Usar", SettingsMsg::LocalUse));
            }
            b.append(&button("Eliminar", SettingsMsg::LocalRemove));
        }
    }
    b
}

/// Cambia las opciones de una lista sin perder la referencia al modelo.
pub(crate) fn set_options(names: &gtk::StringList, list: &[String]) {
    let refs: Vec<&str> = list.iter().map(String::as_str).collect();
    names.splice(0, names.n_items(), &refs);
}

pub(crate) fn clear(b: &gtk::Box) {
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
}
