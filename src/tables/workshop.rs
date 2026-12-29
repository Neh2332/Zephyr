use crate::re::Re;

pub static LONGEST: i64 = 3000;
pub static MOST_OUT: i64 = 4000;
pub static PATIENCE: i64 = 120;
pub static NEVER: Re = Re::new(r"\b(?:format-volume|clear-disk|initialize-disk|remove-partition|diskpart|bcdedit|bootrec|vssadmin|wbadmin|cipher\s+/w|(?:set|add|remove)-mppreference|set-executionpolicy|netsh|new-netfirewallrule|set-netfirewallprofile|disable-\w+|invoke-expression|iex|start-bitstransfer|certutil|bitsadmin|mshta|regsvr32|rundll32|new-localuser|net\s+(?:user|localgroup)|schtasks|register-scheduledtask|new-service|sc(?:\.exe)?\s+(?:create|delete|config)|cmdkey|vaultcmd|takeown|icacls|runas|start-process\b.*\brunas|convertto-securestring|convertfrom-securestring|get-clipboard)\b|\bformat\s+[a-z]:|\breg(?:\.exe)?\s+(?:add|delete|import|save)\b|\bhk(?:lm|cu|cr|u):|downloadstring|downloadfile|frombase64string|net\.webclient|\.sockets|reflection\.assembly|\|\s*(?:cmd|powershell|pwsh|bash|sh)\b|\bgit\s+clean\s+-\w*f|\brobocopy\b.*/(?:mir|purge)\b|::delete\(|\bclear-recyclebin\b", "i");
pub static SWEEPS: Re = Re::new(r"\b(?:remove-item|rm|del|rd|rmdir|erase|ri)\b", "i");
pub static WIDE: Re = Re::new(r"(?:[a-z]:|~|\$home|\$pwd|%userprofile%|%systemdrive%|\$env:\w+|\.\.?)?(?:[\\/](?:\.\.)?)*(?:\*(?:\.\*)?)?|.*[\\/]\*(?:\.\*)?|(?:[a-z]:)?[\\/](?:(?:windows|program files[^\\/]*|programdata)(?:[\\/].*)?|users(?:[\\/][^\\/]+)?[\\/]?)|(?:~|\$home|%userprofile%|\$env:userprofile)[\\/](?:desktop|documents|downloads|pictures|videos|music|onedrive|appdata)[\\/]?|(?:[a-z]:)?[\\/]users[\\/][^\\/]+[\\/](?:desktop|documents|downloads|pictures|videos|music|onedrive[^\\/]*|appdata)[\\/]?", "i");
pub static PRIVATE_NAMES: Re = Re::new("KEY|TOKEN|SECRET|PASSWORD|CREDENTIAL|ANTHROPIC|CLAUDE|AWS_|AZURE_", "i");
pub static SCRIPT: [(&'static str, Re); 3] = [
    ("photoshop", Re::new(r"\b(?:File|Folder|Socket|system|eval|Function|BridgeTalk|callSystem|ExternalObject|loadLibrary|include|evalFile|executeScript|doJavaScript)\b|#include|#target|\\[xu][0-9a-f]", "i")),
    ("autocad", Re::new(r"\b(?:shell|sh|start|startapp|netload|appload|arx|arxload|vbaload|vbarun|vbastmt|vl-\w+|vlax-\w+|open|load|autoload|script|dos_\w+|filedia|secureload|trustedpaths|acadlspasdoc|eval|read)\b", "i")),
    ("illustrator", Re::new(r"\b(?:File|Folder|Socket|system|eval|Function|BridgeTalk|callSystem|ExternalObject|loadLibrary|include|evalFile|executeScript|doJavaScript)\b|#include|#target|\\[xu][0-9a-f]", "i")),
];
pub static IDS: &'static [(&'static str, &'static str)] = &[
    ("photoshop", "Photoshop.Application"),
    ("illustrator", "Illustrator.Application"),
    ("autocad", "AutoCAD.Application"),
];
pub static IMPORTS: &'static [&'static str] = &["bmesh", "bpy", "math", "mathutils", "random"];
pub static BANNED: &'static [&'static str] = &["breakpoint", "compile", "delattr", "eval", "exec", "getattr", "globals", "input", "locals", "memoryview", "open", "setattr", "vars"];
pub static BANNED_PARTS: &'static [&'static str] = &["app", "console", "driver_add", "driver_namespace", "export_anim", "export_mesh", "export_scene", "extensions", "image", "import_anim", "import_mesh", "import_scene", "libraries", "msgbus", "os", "path_open", "preferences", "render", "script", "sound", "sys", "text", "texts", "url_open", "utils", "wm"];
