//! CPU rasterization runs only in the isolated document child, never on capture.
use anyhow::{ensure, Context, Result};
use std::path::Path;
const MAX_PAGES: usize = 5000;
const MAX_CACHE: u64 = 512 * 1024 * 1024;
pub fn render(source: &Path, output: &Path) -> Result<usize> {
    ensure!(
        std::fs::metadata(source)?.len() <= 64 * 1024 * 1024,
        "PDF exceeds 64 MB"
    );
    let pdf = hayro::hayro_syntax::Pdf::new(std::fs::read(source)?)
        .context("Cannot open PDF for page rendering")?;
    ensure!(
        !pdf.pages().is_empty() && pdf.pages().len() <= MAX_PAGES,
        "PDF must contain 1–5,000 pages"
    );
    std::fs::create_dir_all(output)?;
    let mut total = 0u64;
    for (index, page) in pdf.pages().iter().enumerate() {
        let (width, height) = page.render_dimensions();
        ensure!(
            width.is_finite() && height.is_finite() && width > 0. && height > 0.,
            "Invalid PDF page dimensions"
        );
        let scale = 1024.0 / width.max(height);
        // A fresh cache per page bounds retained resources in long documents.
        let rendered = hayro::render(
            page,
            &hayro::RenderCache::new(),
            &Default::default(),
            &Default::default(),
            &hayro::PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: hayro::vello_cpu::color::palette::css::WHITE,
            },
        );
        let bytes = rendered.into_png().context("Cannot encode PDF page")?;
        total += bytes.len() as u64;
        ensure!(total <= MAX_CACHE, "PDF page images exceed 512 MB");
        std::fs::write(output.join(format!("pdf-page-{}.png", index + 1)), bytes)?;
    }
    Ok(pdf.pages().len())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renders_every_page_while_preserving_extracted_text() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("fixture.pdf");
        let content =
            "0 0 1 rg 40 40 100 100 re f BT /F1 12 Tf 40 740 Td (Visual page fixture) Tj ET";
        let objects=vec!["<< /Type /Catalog /Pages 2 0 R >>".to_string(),"<< /Type /Pages /Kids [3 0 R 6 0 R] /Count 2 >>".into(),"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".into(),"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),format!("<< /Length {} >>\nstream\n{}\nendstream",content.len(),content),"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".into()];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![];
        for (index, obj) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", index + 1, obj).as_bytes());
        }
        let xref = pdf.len();
        pdf.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
        );
        for offset in offsets {
            pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF",
                objects.len() + 1
            )
            .as_bytes(),
        );
        std::fs::write(&source, pdf).unwrap();
        let output = dir.path().join("pages");
        assert_eq!(render(&source, &output).unwrap(), 2);
        for page in 1..=2 {
            let image = image::open(output.join(format!("pdf-page-{page}.png")))
                .unwrap()
                .to_rgb8();
            assert!(image.width() <= 1024 && image.height() <= 1024);
            assert!(image.pixels().any(|pixel| pixel.0 != [255, 255, 255]));
        }
        let parts = crate::document_parser::extract(&source).unwrap();
        assert!(parts
            .iter()
            .any(|p| p.location == "Page 1" && p.text.contains("Visual page fixture")));
        assert!(parts.iter().any(|p| p.location == "Page 2"));
        // Reproduce the reported startxref failure without committing a PDF.
        let original = std::fs::read(&source).unwrap();
        let marker = original
            .windows(9)
            .rposition(|s| s == b"startxref")
            .unwrap();
        let mut broken = original[..marker].to_vec();
        broken.extend_from_slice(b"startxref\n999999999\n%%EOF");
        std::fs::write(&source, &broken).unwrap();
        assert!(pdf_extract::extract_text_by_pages(&source).is_err());
        let repaired = crate::document_parser::extract(&source).unwrap();
        assert!(repaired
            .iter()
            .any(|p| p.location == "Page 2" && p.text.contains("Visual page fixture")));
        assert_eq!(std::fs::read(&source).unwrap(), broken);
        assert_eq!(
            render(&source, &dir.path().join("recovered-images")).unwrap(),
            2
        );
        // A newer xref-stream revision must not be silently replaced with the
        // older traditional table when its final pointer cannot be recovered.
        let mut newer=original[..marker].to_vec();
        newer.extend_from_slice(b"7 0 obj\n<< /Type /XRef >>\nendobj\nstartxref\n999999999\n%%EOF");
        std::fs::write(&source,&newer).unwrap();
        assert!(crate::document_parser::extract(&source).is_err());
        assert_eq!(std::fs::read(&source).unwrap(),newer);

    }
    #[test]
    fn malformed_pdf_returns_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("bad.pdf");
        std::fs::write(&source, b"not a pdf").unwrap();
        assert!(render(&source, &dir.path().join("pages")).is_err());
    }
}
