//! Vidéo YouTube retrouvée par son titre dans l'historique d'un lecteur.

use serde::Deserialize;

#[derive(Deserialize)]
struct Entry {
    id: String,
    title: String,
}

/// Identifiant de la vidéo de ce titre, parmi des fiches de la plus récente à la plus ancienne.
pub fn find<'a>(entries: impl IntoIterator<Item = &'a str>, title: &str) -> Option<String> {
    let title = title.trim();
    entries
        .into_iter()
        .filter_map(|e| serde_json::from_str::<Entry>(e).ok())
        .find(|e| !title.is_empty() && e.title.trim() == title && valid(&e.id))
        .map(|e| e.id)
}

/// Seule cette forme peut entrer dans une adresse.
fn valid(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Miniature au format large, sans bandes noires.
pub fn cover_path(id: &str) -> String {
    format!("/vi/{id}/mqdefault.jpg")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retrouve_la_video() {
        let all = [
            r#"{"id":"abcdefghij_","title":"Une autre"}"#,
            "illisible",
            r#"{"id":"AB-DEFGHIJ1","title":"Ma vidéo ","duration_secs":12}"#,
            r#"{"id":"ancienne__1","title":"Ma vidéo"}"#,
        ];
        assert_eq!(find(all, "Ma vidéo").as_deref(), Some("AB-DEFGHIJ1"));
        assert_eq!(find(all, "Inconnue"), None);
        assert_eq!(find([r#"{"id":"abcdefghij_","title":""}"#], ""), None);
        assert_eq!(find([r#"{"id":"../../autre","title":"x"}"#], "x"), None);
        assert_eq!(cover_path("AB-DEFGHIJ1"), "/vi/AB-DEFGHIJ1/mqdefault.jpg");
    }
}
