use std::path::PathBuf;
use std::sync::OnceLock;

use ocrs::{ImageSource, OcrEngine, OcrEngineParams, TextItem};
use rten::Model;

use super::Line;
use crate::fetch::Source;
use crate::frame::Frame;
use crate::store;

pub const MODELS: [Source; 2] = [
    Source { name: "text-detection.onnx", from: "https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx", size: 2_499_479, sha256: "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe" },
    Source { name: "text-recognition.onnx", from: "https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx", size: 9_713_177, sha256: "86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5" },
];

pub fn folder() -> PathBuf {
    std::env::var_os("ZEPHYR_OCR").map_or_else(|| store::at("models").join("ocr"), PathBuf::from)
}

pub fn engine() -> Option<&'static OcrEngine> {
    static MADE: OnceLock<OcrEngine> = OnceLock::new();
    if let Some(engine) = MADE.get() {
        return Some(engine);
    }
    let [detection_model, recognition_model] = MODELS.map(|one| Model::load_file(folder().join(one.name)).ok());
    let engine = OcrEngine::new(OcrEngineParams { detection_model: Some(detection_model?), recognition_model: Some(recognition_model?), ..Default::default() }).ok()?;
    Some(MADE.get_or_init(|| engine))
}

pub fn read_words(picture: &Frame) -> Vec<Line> {
    let Some(engine) = engine() else { return Vec::new() };
    let rgb: Vec<u8> = picture.bgra.chunks_exact(4).flat_map(|pixel| [pixel[2], pixel[1], pixel[0]]).collect();
    let read = || -> Option<Vec<Line>> {
        let input = engine.prepare_input(ImageSource::from_bytes(&rgb, (picture.wide as u32, picture.tall as u32)).ok()?).ok()?;
        let lines = engine.find_text_lines(&input, &engine.detect_words(&input).ok()?);
        let found = engine.recognize_text(&input, &lines).ok()?;
        Some(found.iter().flatten().map(|line| line.words().map(|word| {
            let area = word.bounding_rect();
            (word.to_string(), (area.left() as f64, area.top() as f64, area.right() as f64, area.bottom() as f64))
        }).collect()).collect())
    };
    read().unwrap_or_default()
}

#[test]
fn printed_words_are_read_from_a_picture() {
    let words = "<svg viewBox='0 0 600 160'><rect width='600' height='160' fill='white'/><text x='30' y='100' font-size='64' font-family='Arial, Liberation Sans, DejaVu Sans'>Hello Zephyr</text></svg>";
    let picture = crate::pictures::render(words, (600, 160)).unwrap();
    if engine().is_none() {
        return println!("no reading models here");
    }
    let start = std::time::Instant::now();
    let lines = read_words(&picture);
    println!("read in {:?}", start.elapsed());
    let said: Vec<&str> = lines.iter().flatten().map(|one| one.0.as_str()).collect();
    assert_eq!(said, ["Hello", "Zephyr"]);
}
