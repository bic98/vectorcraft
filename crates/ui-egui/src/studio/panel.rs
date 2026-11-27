//! The PAULGA Studio panel (Window › PAULGA Studio): how the connection is doing, and the switch
//! that turns it on and off. Everything it does goes through `studio.connect` and
//! `studio.disconnect`.

use craft::ui::buttons::Button;
use craft::ui::contract::{Props as _, Show as _, ShowContainer as _, clicked};
use craft::ui::display::{Divider, Shade, Text};
use craft::ui::layout_components::Row;
use craft::ui::style::TypeRole;
use egui::Ui;
use serde_json::json;

use super::Phase;
use crate::VectorcraftApp;
use crate::panels::doc_info::row;

/// The panel body.
pub fn show(app: &mut VectorcraftApp, ui: &mut Ui) {
    let Some(link) = app.studio.clone() else {
        Text::new(tl!(super::UNAVAILABLE).to_string()).shade(Shade::Muted).show(ui);
        return;
    };
    let s = link.snapshot();
    // Words carry the state; nothing is said by colour alone.
    Text::new(tl!(s.phase.label()).to_string()).role(TypeRole::Heading).show(ui);
    if let Some(note) = &s.note {
        Text::new(crate::i18n::message(crate::i18n::current(), note)).shade(Shade::Muted).show(ui);
    }
    let mut act = None;
    Row::new().fill_width().show(ui, |ui, _| {
        let (label, command) = if s.wanted { (tl!("Disconnect"), "studio.disconnect") } else { (tl!("Connect"), "studio.connect") };
        if clicked(&Button::new(label).show(ui)) {
            act = Some(command);
        }
        let waiting = s.wanted && matches!(s.phase, Phase::Searching | Phase::Refused);
        if clicked(&Button::new(tl!("Try Again")).enabled(waiting).show(ui)) {
            act = Some("studio.connect");
        }
    });
    if let Some(command) = act
        && let Err(error) = app.run(command, json!({}))
    {
        app.status(error);
    }
    Divider::horizontal().show(ui);
    // A click on a value copies it, as in Document Info (upstream's `row` now reports the click).
    let mut copied = None;
    let mut line = |ui: &mut Ui, label: &str, value: String| {
        if row(ui, label, &value) {
            copied = Some(value);
        }
    };
    line(ui, tl!("Document"), s.document.name.clone().unwrap_or_else(|| tl!("None").to_string()));
    if let Some(version) = &s.studio_version {
        line(ui, tl!("Studio version"), version.clone());
    }
    if let Some(port) = s.port {
        line(ui, tl!("Port"), port.to_string());
    }
    line(ui, tl!("Tools run"), s.tools_run.to_string());
    if let Some(tool) = &s.last_tool {
        line(ui, tl!("Last tool"), tool.clone());
    }
    if let Some(text) = copied {
        app.clipboard_out = Some(text);
        app.status("Copied the value");
    }
    Divider::horizontal().show(ui);
    Text::new(
        tl!("PAULGA Studio on this computer can read the open document, capture a picture of it and run PAULGA Vector commands in it. Each change is an undo step.")
            .to_string(),
    )
    .shade(Shade::Muted)
    .show(ui);
}
