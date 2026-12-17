/// Apply EmbeddingGemma2 asymmetric retrieval prefixes.
pub fn format_for_embeddinggemma(text: &str, title: Option<&str>, is_query: bool) -> String {
    if is_query {
        format!("task: search result | query: {}", text.trim())
    } else {
        let title_str = title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or("none");
        format!(
            "title: {} | text: {}",
            title_str.chars().take(200).collect::<String>(),
            text.trim()
        )
    }
}

/// Returns true when the configured model identifier appears to be an EmbeddingGemma model.
pub fn is_embeddinggemma_model(model: &str) -> bool {
    let lower = model.to_ascii_lowercase();
    lower.contains("embeddinggemma")
        || lower.contains("embedding-gemma")
        || lower.contains("embedding_gemma")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbeddingInputFormat {
    Plain,
    EmbeddingGemma,
}

impl EmbeddingInputFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::EmbeddingGemma => "embeddinggemma",
        }
    }

    pub fn resolve(model: &str, override_format: Option<&str>) -> Self {
        match override_format.map(str::trim) {
            Some("plain") => Self::Plain,
            Some("embeddinggemma") => Self::EmbeddingGemma,
            _ => {
                if is_embeddinggemma_model(model) {
                    Self::EmbeddingGemma
                } else {
                    Self::Plain
                }
            }
        }
    }

    pub fn format_input(self, text: &str, title: Option<&str>, is_query: bool) -> String {
        match self {
            Self::Plain => text.to_string(),
            Self::EmbeddingGemma => format_for_embeddinggemma(text, title, is_query),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embeddinggemma_prefixes_match_native_contract() {
        assert_eq!(
            format_for_embeddinggemma("  quarterly revenue  ", None, true),
            "task: search result | query: quarterly revenue"
        );
        assert_eq!(
            format_for_embeddinggemma("  budget approved  ", Some("Q4 Sync"), false),
            "title: Q4 Sync | text: budget approved"
        );
        assert_eq!(
            format_for_embeddinggemma("  budget approved  ", Some("   "), false),
            "title: none | text: budget approved"
        );
    }

    #[test]
    fn auto_detects_embeddinggemma_and_respects_overrides() {
        assert_eq!(
            EmbeddingInputFormat::resolve("embeddinggemma2", None),
            EmbeddingInputFormat::EmbeddingGemma
        );
        assert_eq!(
            EmbeddingInputFormat::resolve("google/embedding-gemma-300m", Some("auto")),
            EmbeddingInputFormat::EmbeddingGemma
        );
        assert_eq!(
            EmbeddingInputFormat::resolve("text-embedding-3-small", None),
            EmbeddingInputFormat::Plain
        );
        assert_eq!(
            EmbeddingInputFormat::resolve("embeddinggemma2", Some("plain")),
            EmbeddingInputFormat::Plain
        );
        assert_eq!(
            EmbeddingInputFormat::resolve("text-embedding-3-small", Some("embeddinggemma")),
            EmbeddingInputFormat::EmbeddingGemma
        );
    }
}
