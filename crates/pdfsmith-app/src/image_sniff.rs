//! Картинка под именем .pdf. Сканеры и «Сохранить как» иногда пишут JPEG с
//! расширением .pdf; PDFium такой файл не откроет, и пользователь видит
//! «файл повреждён», хотя скан целый. Формат узнаём по первым байтам, чтобы
//! вместо этого предложить открыть картинку как PDF или программой для картинок.

use std::io::Read;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageKind {
    Jpeg,
    Png,
    Gif,
    Bmp,
    Tiff,
    Webp,
}

impl ImageKind {
    pub fn name(self) -> &'static str {
        match self {
            ImageKind::Jpeg => "JPEG",
            ImageKind::Png => "PNG",
            ImageKind::Gif => "GIF",
            ImageKind::Bmp => "BMP",
            ImageKind::Tiff => "TIFF",
            ImageKind::Webp => "WebP",
        }
    }

    /// Расширение, под которым картинку поймёт программа просмотра.
    pub fn ext(self) -> &'static str {
        match self {
            ImageKind::Jpeg => "jpg",
            ImageKind::Png => "png",
            ImageKind::Gif => "gif",
            ImageKind::Bmp => "bmp",
            ImageKind::Tiff => "tif",
            ImageKind::Webp => "webp",
        }
    }
}

/// Формат картинки по началу файла; `None` — не картинка (или формат нам не нужен).
pub fn sniff(head: &[u8]) -> Option<ImageKind> {
    if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(ImageKind::Jpeg)
    } else if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(ImageKind::Png)
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        Some(ImageKind::Gif)
    } else if head.starts_with(b"II*\0") || head.starts_with(b"MM\0*") {
        Some(ImageKind::Tiff)
    } else if head.len() >= 12 && head.starts_with(b"RIFF") && &head[8..12] == b"WEBP" {
        Some(ImageKind::Webp)
    } else if head.len() >= 14 && head.starts_with(b"BM") && head[6..10] == [0, 0, 0, 0] {
        // «BM» слишком короткая метка: требуем ещё нулевые зарезервированные байты заголовка.
        Some(ImageKind::Bmp)
    } else {
        None
    }
}

pub fn sniff_file(path: &Path) -> Option<ImageKind> {
    let mut head = [0u8; 16];
    let mut f = std::fs::File::open(path).ok()?;
    let mut n = 0;
    // Сетевая шара может отдать меньше за один read.
    while n < head.len() {
        match f.read(&mut head[n..]) {
            Ok(0) | Err(_) => break,
            Ok(k) => n += k,
        }
    }
    sniff(&head[..n])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_images_by_their_first_bytes() {
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, b'J', b'F', b'I', b'F']), Some(ImageKind::Jpeg));
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"), Some(ImageKind::Png));
        assert_eq!(sniff(b"GIF89a\x01\0\x01\0"), Some(ImageKind::Gif));
        assert_eq!(sniff(b"II*\0\x08\0\0\0"), Some(ImageKind::Tiff));
        assert_eq!(sniff(b"MM\0*\0\0\0\x08"), Some(ImageKind::Tiff));
        assert_eq!(sniff(b"RIFF\x24\0\0\0WEBPVP8 "), Some(ImageKind::Webp));
        assert_eq!(sniff(b"BM\x36\0\x0c\0\0\0\0\0\x36\0\0\0"), Some(ImageKind::Bmp));
    }

    #[test]
    fn pdf_and_other_files_are_not_images() {
        assert_eq!(sniff(b"%PDF-1.4\n%\xd3\xf4\xcc\xe1"), None);
        assert_eq!(sniff(b""), None);
        assert_eq!(sniff(&[0xFF, 0xD8]), None);
        // Текст, начинающийся с «BM», — не BMP.
        assert_eq!(sniff(b"BMW service book"), None);
        assert_eq!(sniff(b"RIFF\x24\0\0\0WAVEfmt "), None);
    }

    #[test]
    fn sniffs_a_jpeg_saved_as_pdf() {
        let dir = std::env::temp_dir().join(format!("pdfsmith-sniff-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("скан.pdf");
        let mut jpeg = Vec::new();
        image::RgbImage::new(4, 4).write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        std::fs::write(&path, &jpeg).unwrap();
        assert_eq!(sniff_file(&path), Some(ImageKind::Jpeg));
        assert_eq!(sniff_file(&dir.join("нет такого.pdf")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
