//! Membaca tulisan di gambar layar dengan OCR bawaan Windows, untuk halaman TikTok yang judul produknya tidak tersedia sebagai elemen.

use windows::core::Result;
use windows::Graphics::Imaging::BitmapDecoder;
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    /// kiri, atas, kanan, bawah dalam piksel
    pub rect: [i32; 4],
}

pub fn read(png: &[u8]) -> std::result::Result<Vec<Line>, String> {
    lines(png).map_err(|e| format!("Tulisan di layar HP tidak bisa dibaca: {}", e.message()))
}

fn lines(png: &[u8]) -> Result<Vec<Line>> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(png)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    let image = BitmapDecoder::CreateAsync(&stream)?.join()?.GetSoftwareBitmapAsync()?.join()?;
    let found = OcrEngine::TryCreateFromUserProfileLanguages()?.RecognizeAsync(&image)?.join()?;
    let mut list = Vec::new();
    for line in found.Lines()? {
        let mut rect = [i32::MAX, i32::MAX, 0, 0];
        for word in line.Words()? {
            let at = word.BoundingRect()?;
            rect = [
                rect[0].min(at.X as i32),
                rect[1].min(at.Y as i32),
                rect[2].max((at.X + at.Width) as i32),
                rect[3].max((at.Y + at.Height) as i32),
            ];
        }
        list.push(Line { text: line.Text()?.to_string(), rect });
    }
    Ok(list)
}
