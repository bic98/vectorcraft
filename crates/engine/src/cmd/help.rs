//! Help → PAULGA and project links (PAULGA Studio, the PAULGA website, the original project and
//! this fork's GitHub repository). The command ids keep the names they had upstream. The commands return the URL; the frontend opens it.

use serde_json::{Value, json};

use super::{CommandSpec, Result, always, cmd};

/// The app's repository name on GitHub.
pub const APP_ID: &str = "vectorcraft";
/// PAULGA Studio (`help.discord`: the id is upstream's; the link is ours).
pub const DISCORD_URL: &str = "https://studio.paulga.com";
pub const WEBSITE_URL: &str = "https://paulga.com";

/// The original project this app is built on.
pub fn app_page_url() -> String {
    format!("https://github.com/storytold/{APP_ID}")
}

/// This fork's source repository.
pub fn github_url() -> String {
    format!("https://github.com/bic98/{APP_ID}")
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(query "help.discord", "PAULGA Studio Website", ["Help"], None, "{} → {url} PAULGA Studio", always, |_, _| url(DISCORD_URL.into())),
        cmd!(query "help.website", "PAULGA Website", ["Help"], None, "{} → {url}", always, |_, _| url(WEBSITE_URL.into())),
        cmd!(query "help.appPage", "VectorCraft, the Original Project", ["Help"], None, "{} → {url} the project this app is built on", always, |_, _| url(app_page_url())),
        cmd!(query "help.github", "PAULGA Vector on GitHub", ["Help"], None, "{} → {url} source code, issues and releases", always, |_, _| url(github_url())),
        cmd!(query "help.links", "Links", [], None, "{} → {discord, website, appPage, github}", always, |_, _| {
            Ok(json!({ "discord": DISCORD_URL, "website": WEBSITE_URL, "appPage": app_page_url(), "github": github_url() }))
        }),
    ]
}

fn url(u: String) -> Result<Value> {
    Ok(json!({ "url": u }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Session;

    #[test]
    fn links() {
        let mut s = Session::new();
        assert_eq!(s.execute("help.discord", &json!({})).unwrap()["url"], "https://studio.paulga.com");
        assert_eq!(s.execute("help.appPage", &json!({})).unwrap()["url"], "https://github.com/storytold/vectorcraft");
        assert_eq!(s.execute("help.github", &json!({})).unwrap()["url"], "https://github.com/bic98/vectorcraft");
        assert_eq!(s.execute("help.links", &json!({})).unwrap()["website"], "https://paulga.com");
    }
}
