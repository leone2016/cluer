//! Capturas de pantalla en la UI: miniatura (doble clic para ampliar) y visor grande.
//! Son solo para la persona: nunca vuelven al asistente.

use cluer_domain::model::{RgbaImage, Screenshot};
use relm4::{
    ComponentSender,
    gtk::{self, gdk, glib, prelude::*},
};

use crate::app::{AppModel, AppMsg};

/// Alto de la miniatura en el chat y en el historial.
const THUMB_HEIGHT: i32 = 30;

/// Captura recién hecha (JPEG/PNG en memoria) → textura.
pub(crate) fn from_shot(shot: &Screenshot) -> Option<gdk::Texture> {
    gdk::Texture::from_bytes(&glib::Bytes::from(&shot.bytes)).ok()
}

/// Captura guardada (ya decodificada del WebP) → textura.
pub(crate) fn from_rgba(img: RgbaImage) -> Option<gdk::Texture> {
    let width = i32::try_from(img.width).ok()?;
    let height = i32::try_from(img.height).ok()?;
    let stride = usize::try_from(img.width).ok()? * 4;
    let bytes = glib::Bytes::from_owned(img.pixels);
    Some(gdk::MemoryTexture::new(width, height, gdk::MemoryFormat::R8g8b8a8, &bytes, stride).upcast())
}

/// Miniatura; con doble clic se abre en grande.
pub(crate) fn thumbnail(texture: &gdk::Texture, sender: &ComponentSender<AppModel>) -> gtk::Picture {
    let pic = gtk::Picture::builder()
        .paintable(texture)
        .can_shrink(true)
        .height_request(THUMB_HEIGHT)
        .width_request(THUMB_HEIGHT * 16 / 10)
        .halign(gtk::Align::End)
        .overflow(gtk::Overflow::Hidden)
        .css_classes(["cluer-thumb"])
        .tooltip_text("Captura enviada al asistente · doble clic para ampliar")
        .build();
    let click = gtk::GestureClick::new();
    let (s, tex) = (sender.clone(), texture.clone());
    click.connect_pressed(move |_, presses, _, _| {
        if presses == 2 {
            s.input(AppMsg::ShowImage(tex.clone()));
        }
    });
    pic.add_controller(click);
    pic
}

/// Página del visor: la imagen grande y un botón para cerrar (un clic en la imagen también cierra).
pub(crate) fn viewer(sender: &ComponentSender<AppModel>) -> (gtk::Box, gtk::Picture) {
    let page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
    let close =
        gtk::Button::builder().label("✕ Cerrar").halign(gtk::Align::End).css_classes(["cluer-pill"]).build();
    let s = sender.clone();
    close.connect_clicked(move |_| s.input(AppMsg::CloseImage));
    page.append(&close);
    let pic = gtk::Picture::builder()
        .can_shrink(true)
        .height_request(crate::view::CONTENT_MAX_HEIGHT)
        .hexpand(true)
        .overflow(gtk::Overflow::Hidden)
        .css_classes(["cluer-thumb"])
        .tooltip_text("Clic para cerrar")
        .build();
    let click = gtk::GestureClick::new();
    let s = sender.clone();
    click.connect_released(move |_, _, _, _| s.input(AppMsg::CloseImage));
    pic.add_controller(click);
    page.append(&pic);
    (page, pic)
}
