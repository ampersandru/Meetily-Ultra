//! Cosine scores are relative evidence, not probabilities. Different modalities
//! can have different background offsets even in the same normalized model space.
use std::collections::HashMap;
pub fn cosine(a: &[f32], b: &[f32]) -> Option<f32> {
    if a.is_empty() || a.len() != b.len() || a.iter().chain(b).any(|v| !v.is_finite()) {
        return None;
    }
    let aa = a.iter().map(|v| v * v).sum::<f32>();
    let bb = b.iter().map(|v| v * v).sum::<f32>();
    if aa <= 1e-12 || bb <= 1e-12 {
        return None;
    }
    Some(a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>() / (aa * bb).sqrt())
}
fn modality(kind: &str) -> &str {
    match kind {
        "video_ocr" | "image_ocr" => "ocr",
        "video" | "image" => "visual",
        _ => "text",
    }
}
#[derive(Default)]
pub struct Calibration {
    owners: HashMap<(String, String), (f32, usize, f32, f32)>,
}
impl Calibration {
    pub fn observe(&mut self, kind: &str, owner: &str, score: f32) {
        let stat = self
            .owners
            .entry((modality(kind).into(), owner.into()))
            .or_default();
        if stat.1 == 0 {
            stat.2 = score;
            stat.3 = score;
        } else {
            stat.2 = stat.2.min(score);
            stat.3 = stat.3.max(score);
        }
        stat.0 += score;
        stat.1 += 1;
    }
    pub fn score(&self, kind: &str, raw: f32) -> f32 {
        let group = modality(kind);
        let stats = self
            .owners
            .iter()
            .filter(|((g, _), _)| g == group)
            .map(|(_, s)| s)
            .collect::<Vec<_>>();
        let count = stats.iter().map(|s| s.1).sum::<usize>();
        let min = stats.iter().map(|s| s.2).fold(f32::INFINITY, f32::min);
        let max = stats.iter().map(|s| s.3).fold(f32::NEG_INFINITY, f32::max);
        if count < 4 || max - min < 1e-5 {
            return if raw >= 0.25 { raw } else { 0.0 };
        }
        let mean = stats.iter().map(|s| s.0 / s.1 as f32).sum::<f32>() / stats.len().max(1) as f32;
        let excess = raw - mean;
        if excess > 1e-5 {
            excess
        } else {
            0.0
        }
    }
}
fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .collect()
}
pub fn ocr_body(text: &str) -> &str {
    if text.starts_with("OCR (may contain recognition errors)") {
        text.split_once(": ").map(|(_, s)| s).unwrap_or(text)
    } else {
        text
    }
}
pub fn useful_ocr(text: &str, query: &str) -> bool {
    let words = tokens(ocr_body(text));
    let meaningful = words
        .iter()
        .filter(|w| w.chars().filter(|c| c.is_alphabetic()).count() >= 3)
        .collect::<Vec<_>>();
    let queries = tokens(query);
    if queries
        .iter()
        .any(|q| q.chars().count() >= 3 && meaningful.iter().any(|w| *w == q))
    {
        return true;
    }
    let letters = meaningful
        .iter()
        .map(|w| w.chars().filter(|c| c.is_alphabetic()).count())
        .sum::<usize>();
    let all = words.iter().map(|w| w.chars().count()).sum::<usize>();
    meaningful.len() >= 3 && letters >= 16 && letters * 2 >= all
}
pub fn indexable_ocr(text: &str) -> bool {
    tokens(text)
        .iter()
        .any(|w| w.chars().filter(|c| c.is_alphabetic()).count() >= 4)
}
/// Old indexes have no row IDs. Require contiguous source text, never a bag of
/// common words; otherwise almost every segment inherits the same chunk score.
pub fn anchors(chunk: &str, text: &str) -> bool {
    let text = text.trim();
    if text.chars().count() >= 16 && chunk.contains(text) {
        return true;
    }
    let source = tokens(chunk);
    let row = tokens(text);
    let size = 12.min(row.len());
    if size < 2 {
        if text.chars().count() < 16 {
            return false;
        }
        let chars = text.chars().collect::<Vec<_>>();
        return chars
            .windows(16)
            .step_by(8)
            .any(|s| chunk.contains(&s.iter().collect::<String>()));
    }
    row.windows(size)
        .step_by((size / 2).max(1))
        .any(|needle| source.windows(size).any(|candidate| candidate == needle))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalization_and_nonfinite_vectors_are_checked() {
        assert!((cosine(&[2., 0.], &[8., 0.]).unwrap() - 1.).abs() < 1e-6);
        assert!(cosine(&[f32::NAN], &[1.]).is_none());
        assert!(cosine(&[0.], &[1.]).is_none());
    }
    #[test]
    fn noisy_logos_do_not_become_semantic_documents() {
        assert!(!useful_ocr(
            "OCR (may contain recognition errors), part 1: Ri\nT\nE\nS",
            "google"
        ));
        assert!(!indexable_ocr("Ri T E"));
        assert!(useful_ocr("Google", "google"));
        assert!(useful_ocr(
            "How smart doorbells share private data",
            "camera"
        ));
    }
    #[test]
    fn common_words_do_not_anchor_unrelated_turns() {
        assert!(!anchors(
            "the person is speaking about private data and it is interesting",
            "the machine is running and it is giving the forecast tomorrow"
        ));
        assert!(anchors(
            "Host: Google stores audio clips from smart speakers.",
            "Google stores audio clips from smart speakers."
        ));
    }
    #[test]
    fn modality_background_does_not_outrank_query_specific_evidence() {
        let mut c = Calibration::default();
        for raw in [0.73, 0.75, 0.73, 0.75] {
            c.observe("video_ocr", "m", raw);
        }
        for raw in [0.49, 0.51, 0.49, 0.51] {
            c.observe("transcript", "m", raw);
        }
        assert_eq!(c.score("video_ocr", 0.74), 0.);
        assert!(c.score("transcript", 0.65) > 0.14);
    }
    #[test]
    fn long_video_does_not_weight_the_baseline_more_than_other_meetings() {
        let mut c = Calibration::default();
        for _ in 0..100 {
            c.observe("video", "long", 0.8);
        }
        c.observe("video", "short", 0.4);
        assert!((c.score("video", 0.8) - 0.2).abs() < 0.0001);
    }
}
