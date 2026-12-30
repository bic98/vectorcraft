use serde_json::json;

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
