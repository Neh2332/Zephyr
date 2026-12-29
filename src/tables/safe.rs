use crate::re::Re;

pub static KEPT_DAYS: i64 = 90;
pub static BIGGEST: i64 = 200000000;
pub static FOLDERS: &'static [(&'static str, &'static str)] = &[
    ("desktop", "{B4BFCC3A-DB2C-424C-B029-7FE99A87C641}"),
    ("documents", "{FDD39AD0-238F-46AF-ADB4-6C85480369C7}"),
    ("downloads", "{374DE290-123F-4565-9164-39C4925E467B}"),
    ("pictures", "{33E28130-4E1E-4676-835A-98395C3BC3BB}"),
    ("videos", "{18989B1D-99B5-455B-841C-AB7C74E4DDFC}"),
    ("music", "{4BD8D571-6D19-48D3-BE97-422220080E43}"),
];
pub static HIDDEN: Re = Re::new(r"^(?:\.|~\$|\$)|^(?:appdata|node_modules|__pycache__|site-packages|venv|env|dist-info|system volume information|\$recycle\.bin)$", "i");
pub static SIGN_INS: Re = Re::new(r"(?:^|[ ._-])(?:id_rsa|id_ed25519|passwords?|passwd|credentials?|secrets?|recovery (?:codes?|keys?)|seed phrase|private key|wallet)(?:[ ._-]|$)|\.(?:pem|ppk|pfx|p12|key|kdbx|kdb|env|ovpn|gpg|asc|wallet|rdp)$", "i");
pub static PROGRAMS: &'static [&'static str] = &[".appx", ".bat", ".cmd", ".com", ".cpl", ".dll", ".exe", ".hta", ".iso", ".jar", ".js", ".jse", ".lnk", ".msi", ".msix", ".pif", ".ps1", ".reg", ".scr", ".url", ".vbs", ".wsf"];
pub static MASKS: [(&'static str, Re); 6] = [("email", Re::new(r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+", "")), ("card", Re::new(r"\b\d(?:[ -]?\d){12,18}\b", "")), ("id", Re::new(r"\b\d{3}[ -]\d{2}[ -]\d{4}\b|\b\d{3}[ -]\d{3}[ -]\d{3}\b(?![ -]?\d)", "")), ("phone", Re::new(r"(?<![\w-])\+?\d{0,3}[ .-]?\(?\d{3}\)?[ .-]\d{3}[ .-]\d{4}\b", "")), ("number", Re::new(r"\b(?=[A-Z-]*\d)[A-Z]{0,4}-?\d{7,12}\b", "")), ("birth date", Re::new(r"(?<=born )[\w ,/-]{6,18}\d|(?<=DOB[: ])\s*[\d/-]{6,10}|(?<=date of birth[: ])\s*[\d/-]{6,10}", "i"))];
