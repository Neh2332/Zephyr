use crate::re::Re;

pub static KINDS: &'static [(&'static str, &'static [&'static str])] = &[
    ("video", &[".avi", ".m4v", ".mkv", ".mov", ".mp4", ".mts", ".webm", ".wmv"]),
    ("audio", &[".aac", ".flac", ".m4a", ".mp3", ".ogg", ".opus", ".wav", ".wma"]),
    ("picture", &[".bmp", ".gif", ".jpeg", ".jpg", ".png", ".tif", ".tiff", ".webp"]),
    ("pdf", &[".pdf"]),
    ("word", &[".docx"]),
    ("spreadsheet", &[".csv", ".xlsx"]),
    ("slides", &[".pptx"]),
    ("text", &[".html", ".ini", ".json", ".log", ".md", ".srt", ".txt", ".xml", ".yaml"]),
    ("zip", &[".zip"]),
];
pub static CALLED: &'static [(&'static str, &'static str)] = &[
    ("video", "videos?|clips?|recordings?|footage|movies?|vlog"),
    ("audio", "audio|songs?|music|podcasts?|sound|voice memos?"),
    ("picture", "pictures?|photos?|images?|screenshots?|pics?|receipts?|scans?"),
    ("pdf", "pdfs?"),
    ("word", "word (?:docs?|documents?|files?)|docx"),
    ("spreadsheet", "spreadsheets?|excel(?: (?:files?|sheets?))?|csv|xlsx|workbooks?"),
    ("slides", "slides?|powerpoints?|presentations?|decks?|pptx"),
    ("zip", "zips?|zip files?"),
];
pub static PLACES: &'static [(&'static str, &'static str)] = &[
    ("desktop", "Desktop"),
    ("documents", "Documents"),
    ("downloads", "Downloads"),
    ("pictures", "Pictures"),
    ("videos", "Videos"),
    ("music", "Music"),
];
pub static SORTED: &'static [(&'static str, &'static str)] = &[
    ("video", "Videos"),
    ("audio", "Audio"),
    ("picture", "Pictures"),
    ("pdf", "PDFs"),
    ("word", "Documents"),
    ("spreadsheet", "Spreadsheets"),
    ("slides", "Presentations"),
    ("text", "Text"),
    ("zip", "Archives"),
];
pub static SMALL: &'static [&'static str] = &["a", "about", "all", "an", "and", "called", "doc", "document", "every", "file", "files", "folder", "for", "from", "i", "in", "it", "last", "latest", "most", "my", "named", "new", "newest", "of", "on", "one", "recent", "selected", "that", "the", "these", "this", "those", "with"];
pub static NOW: Re = Re::new(r"\b(?:this|these|selected|it|them|those|that)\b", "i");
pub static LATEST: Re = Re::new(r"\b(?:latest|newest|last|most recent|recent)\b", "i");
pub static PICTURE_KINDS: &'static [(&'static str, &'static str)] = &[
    (".jpg", "JPEG"),
    (".jpeg", "JPEG"),
    (".png", "PNG"),
    (".webp", "WEBP"),
    (".bmp", "BMP"),
    (".gif", "GIF"),
    (".tif", "TIFF"),
    (".tiff", "TIFF"),
    (".pdf", "PDF"),
];
