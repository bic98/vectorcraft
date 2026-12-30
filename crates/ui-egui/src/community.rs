//! PAULGA and project links: the PAULGA Studio button (app bar) and the URLs About and Home list.
//! Icons are Lucide's (ISC).

use craft::behavior::IconId;
use craft::ui::buttons::Button;
use craft::ui::contract::{Props, Show};
use craft::ui::primitives::IconSpec;
use egui::Ui;

use crate::VectorcraftApp;

/// The PAULGA Studio button: the app's filled push button with no edge. It brings PAULGA Studio's
/// window forward, or starts Studio ([`crate::studio::open`]).
pub fn discord_button(app: &mut VectorcraftApp, ui: &mut Ui) {
    let icon = IconSpec::svg(IconId::new("external-link"));
    let shown = Button::new(tl!("PAULGA Studio")).icon(icon).tooltip(tl!("Show PAULGA Studio, or start it")).show(ui);
    if shown.clicks > 0 {
        crate::studio::open(app);
    }
}

/// The website, app page and GitHub links as (English label, URL), in that order: the one source
/// About and Home list them from.
pub fn link_urls(app: &mut VectorcraftApp) -> [(&'static str, String); 3] {
    let l = app.session.execute("help.links", &serde_json::json!({})).unwrap_or_default();
    let url = |k: &str| l[k].as_str().unwrap_or("").to_string();
    [
        (tl!("PAULGA website"), url("website")),
        (tl!("VectorCraft, the original project"), url("appPage")),
        (tl!("Source code on GitHub"), url("github")),
    ]
}
