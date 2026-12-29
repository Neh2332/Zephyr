use crate::re::Re;

pub static SPEECH: &'static str = "parakeet-unified-en-0.6b-Q8_0.gguf";
pub static DETECTOR: &'static str = "silero-vad-v6.2-F32.gguf";
pub static SHARP: &'static str = "cohere-transcribe-2.0-Q5_K_M.gguf";
pub static TURN: &'static str = "smart-turn-v3.2-F32.gguf";
pub static SOURCES: &'static [(&'static str, (&'static str, i64, &'static str))] = &[
    ("parakeet-unified-en-0.6b-Q8_0.gguf", ("https://huggingface.co/handy-computer/parakeet-unified-en-0.6b-gguf/resolve/main/parakeet-unified-en-0.6b-Q8_0.gguf", 731357568, "4b50b6dd862bf6e346929aaf4f5eaacec003bfa3f56462d6c874b41ef2f38795")),
    ("silero-vad-v6.2-F32.gguf", ("https://huggingface.co/handy-computer/silero-vad-v6.2-gguf/resolve/main/silero-vad-v6.2-F32.gguf", 1241056, "0d871a800c420fdd5d1b17a3aea4296d1c39608f0ff4a9295eb76457eb1c88e6")),
    ("cohere-transcribe-2.0-Q5_K_M.gguf", ("https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/main/cohere-transcribe-2.0-Q5_K_M.gguf", 1660023168, "dc4636fdfaee6f073eedc9f596277571b0d8ae978d5cb350aea1b68f9b1d6c72")),
    ("smart-turn-v3.2-F32.gguf", ("https://huggingface.co/handy-computer/smart-turn-v3.2-gguf/resolve/main/smart-turn-v3.2-F32.gguf", 32075328, "7c3d8410ed81d11380e47eb8bde21b8277573f36827f09ed841b62cce9e4135d")),
];
pub static TOO_SLOW: f64 = 1.2;
pub static GRACE: f64 = 0.45;
pub static SOONER: f64 = 0.6;
pub static LATER: f64 = 1.8;
pub static HANGING: Re = Re::new(r"\b(?:and|then|to|the|a|an|my|your|of|at|with|from|into|or|but|because|if|when|called|named|saying|says|it's|i|can|could|also|um|uh)\W*$", "i");
pub static AWAKE_TONE: i64 = 20;
pub static AWAKE_LEVEL: f64 = 0.001;
pub static RATE: i64 = 16000;
pub static NO_SPEECH: i64 = 6;
pub static LONGEST: i64 = 60;
pub static HEAD_START: f64 = 0.2;
pub static LEAD_IN: i64 = 20;
pub static SURE: i64 = 4;
pub static PARTLY: f64 = 0.4;
pub static PARTLY_UNTIL: i64 = 20;
pub static HURRIED: f64 = 0.35;
pub static FILLER: Re = Re::new(r"(?:^|(?<=\s))(?:u+m+|u+h+|u+h+m+|e+r+m*|h+m+)[,.]*(?:\s+|$)", "i");
