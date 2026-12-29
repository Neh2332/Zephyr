use std::sync::LazyLock;

use crate::files::{called, kind_said};
use crate::kit::{A_FILE, KINDS, POINTS};
use crate::re::{Caps, Re};
use crate::rx;
use crate::{desk, routines};

type Step = fn(&Caps) -> Option<String>;

pub struct Said {
    pub shape: Re,
    pub step: Step,
}

const THIS: &str = r"(?:this|it|that|these|them|those|the selected (?:files?|ones?))";
const PLACE: &str = r"(?:my |the )?(?:downloads?|desktop|documents?|pictures?|videos?|music)(?: folder)?";
const TYPE: &str = r"(?:png|jpe?g|webp|gif|bmp|tiff?|pdf|csv|xlsx|excel|spreadsheet)";
const TODO: &str = r"to[- ]?do(?:s| list)?";
const TIME: &str = r"\d+(?::\d\d){1,2}";
const SPOTS: &str = r"(?:silences?|pauses?|dead air|(?:quiet|silent) parts|gaps|filler words|fillers|ums(?: and (?:ahs|uhs))?)";

fn or<'t>(text: &'t str, usual: &'t str) -> &'t str {
    if text.is_empty() { usual } else { text }
}

fn sure_kind(text: &str) -> bool {
    !kind_said(text).is_empty() || rx!(r"\b(?:files?|documents?|docs?|contract|lease|invoice|resume)\b", "i").found(text)
}

pub static SPOKEN: LazyLock<Vec<Said>> = LazyLock::new(|| {
    let clip = format!(r"(?:[^|]*?\b(?:{}|{}|interview|episode|talk|vlog)\b[^|]*?|[^|]*?\.(?:mp4|mov|mkv|m4v|webm|mp3|wav|m4a)|{THIS})", called("video"), called("audio"));
    let pics = format!(r"(?:[^|]*?\b(?:{})\b[^|]*?|[^|]*?\.(?:png|jpe?g|webp)|{THIS})", called("picture"));
    let shapes: Vec<(String, Step)> = vec![
        (r"(?:let me |i'?ll |i want to |i'm going to )?(?:teach|show) you (?:how to|how i|a routine called|the routine for) (?P<n>[^|]+)|(?:watch|learn) (?:me|how i) (?P<m>[^|]+?)(?: and learn(?: it)?)?".into(), |m| {
            Some(routines::called(m.first_of(&["n", "m"]))).filter(|name| !name.is_empty()).map(|name| format!("teach | {name}"))
        }),
        (r"(?:i'?m )?(?:done|finished) (?:showing|teaching) you|(?:stop|finish|save) (?:watching(?: me)?|learning|(?:this|that|the) routine)|that'?s (?:it|how)(?:,)? (?:save it|you do it|save the routine)".into(), |_| Some("taught".into())),
        (r"(?:what|which|list|show me)(?: are)?(?: all)?(?: my| the)? routines?(?: do you (?:have|know))?".into(), |_| Some("routines".into())),
        (r"(?:forget|delete|remove) (?:the |my )?(?P<n>.+?) routine".into(), |m| routines::matching(m.name("n")).map(|_| format!("forgetroutine | {}", m.name("n")))),
        (r"(?:run|do|use|start) (?:the |my )?(?P<n>.+?)(?: routine)? (?:for|on|with) (?:every|each|all)(?: the)? (?:rows?|lines?|customers?|person|people|names?) (?:in|of|from|on) (?P<f>[^|]+)".into(), |m| {
            routines::matching(m.name("n")).map(|_| format!("runrows | {} | {}", m.name("n"), m.name("f")))
        }),
        (r"(?:run|do|use|start) (?:the |my )?(?P<n>.+?)(?: routine)?(?: (?:with|for|using) (?P<v>[^|]+))?".into(), |m| routines::matching(m.name("n")).map(|name| format!("run | {name} | {}", m.name("v")))),
        (format!(r"(?:add|put) (?P<t>[^|]+?) (?:to|on|onto) (?:my |the )?{TODO}"), |m| {
            let thing = m.name("t");
            Some(if rx!(r"\b(?:call|meeting)\b", "i").found(thing) && desk::TITLES.found(thing) { "calltodo".into() } else { format!("todo | {thing}") })
        }),
        (format!(r"(?:turn|make) (?:the |my )?(?:{TODO}|action items|tasks|notes) (?:from|of) (?:my |the )?(?:last |latest )?(?:call|meeting)(?: notes)? into (?:my |a )?{TODO}"), |_| Some("calltodo".into())),
        (format!(r"(?:what'?s|what is|show me|read(?: me)?|open)(?: left)?(?: on| in)? (?:my |the )?{TODO}"), |_| Some("todos".into())),
        (r"what do i (?:have|need) (?:left )?to do(?: today)?".into(), |_| Some("todos".into())),
        (format!(r"(?:cross|tick|check) (?:off )?(?P<t>[^|]+?)(?: off)?(?: (?:my|the) {TODO})?"), |m| desk::todo_named(m.name("t")).then(|| format!("tododone | {}", m.name("t")))),
        (format!(r"mark (?P<t>[^|]+?) (?:as )?(?:done|finished|complete)(?: on (?:my|the) {TODO})?"), |m| desk::todo_named(m.name("t")).then(|| format!("tododone | {}", m.name("t")))),
        (r"(?:learn|copy) (?:my writing style|how i write)(?: from (?P<f>[^|]+))?".into(), |m| Some(format!("style | {}", or(m.name("f"), "copied")))),
        (r"(?:forget|reset) (?:my writing style|how i write)".into(), |_| Some("forgetstyle".into())),
        (r"(?:save|grab|copy|get|export) (?:this|that|the) table(?: (?:on|from) (?:this|the) (?:page|site|screen))?(?: (?:to|as|into) (?:a |an )?(?:spreadsheet|excel(?: file)?))?".into(), |_| Some("grab".into())),
        (r"fill (?:in |out )?(?:this|the) form (?:in |out )?(?:from|with|using) (?:row (?P<n>\d+) (?:of|in|from) )?(?P<f>FILE)".into(), |m| Some(format!("form | {} | {}", m.name("f"), m.name("n")))),
        (r"print (?P<f>FILE|(?:this|the selected) files?)(?: (?P<n>\d+) times)?".into(), |m| Some(format!("print | {} | {}", m.name("f"), or(m.name("n"), "1")))),
        (r"(?:scan|use the scanner)(?: (?:a|this|the))?(?: (?:page|document|paper))?(?: (?:on|from|with) the (?:scanner|printer))".into(), |_| Some("scan".into())),
        (r"(?:read|scan|what does|check) (?:the|this|that) (?:qr|bar ?)(?: ?code)?(?: (?:on (?:my |the )?screen|say|here))?".into(), |_| Some("readcode | screen".into())),
        (r"(?:make|create) (?:me )?a qr(?: code)? (?:for|of|to|with|that says) (?P<t>[^|]+)".into(), |m| Some(format!("makecode | {}", m.name("t")))),
        (r"(?:find|where is|where's|locate|look for)(?: my| the| that)? (?P<f>FILE)".into(), |m| {
            (!rx!(r"\b(?:duplicates?|online|google|youtube|web|screen|page|website|amazon|and|then)\b", "i").found(m.name("f"))).then(|| format!("find | {}", m.name("f")))
        }),
        (r"(?:search|look)(?: (?:in|through|inside))?(?: all)?(?: of)? my (?:files|documents|pdfs) for (?P<f>.+)|which (?:file|document|pdf|contract|invoice)s? (?:mentions?|says?|contains?|talks? about) (?P<g>.+)".into(), |m| {
            Some(format!("search | {}", m.first_of(&["f", "g"])))
        }),
        (format!(r"(?:open|show me)(?: up)? (?P<f>{PLACE})"), |m| (m.name("f").to_lowercase().contains("folder") || rx!("downloads|documents", "i").found(m.name("f"))).then(|| format!("open | {}", m.name("f")))),
        (format!(r"open(?: up)? (?:my |the )?(?P<f>(?:latest|newest|last|most recent) (?:{KINDS}|file|document|download)|[\w' -]{{2,60}} (?:pdf|spreadsheet|word document|powerpoint)|[\w' .-]+\.(?:pdf|docx|xlsx|pptx|csv|txt|png|jpg|mp4|mp3))"), |m| Some(format!("open | {}", m.name("f")))),
        (format!(r"(?:sort|organi[sz]e|clean up|tidy(?: up)?) (?P<f>{PLACE})(?: (?:by|into) (?P<h>types?|kinds?|dates?|months?)(?: folders)?)?"), |m| Some(format!("sort | {} | {}", m.name("f"), or(m.name("h"), "type")))),
        (format!(r"rename (?P<f>FILE|{THIS}) (?:to|as) (?P<h>[^|]+)"), |m| {
            (sure_kind(m.name("f")) || POINTS.found(m.name("f")) && m.at(0).to_lowercase().contains("file")).then(|| format!("rename | {} | {}", m.name("f"), m.name("h")))
        }),
        (format!(r"(?:convert|turn|change|save|export|make) (?P<f>FILE|{THIS}) (?:in)?(?:to|as)(?: an?)? (?P<h>{TYPE})s?(?: files?)?"), |m| Some(format!("convert | {} | {}", m.name("f"), m.name("h")))),
        (format!(r"zip(?: up)? (?P<f>FILE|{THIS})(?: (?:as|called|named) (?P<h>[^|]+))?"), |m| Some(format!("zip | {} | {}", m.name("f"), m.name("h")))),
        (format!(r"(?:unzip|extract|unpack) (?P<f>FILE|{THIS})"), |m| Some(format!("unzip | {}", m.name("f")))),
        (format!(r"(?:find|show me|are there|do i have|look for)(?: any| the| all)?(?: my)? duplicates?(?: files| photos| pictures)?(?: in (?P<f>{PLACE}))?"), |m| Some(format!("same | {}", or(m.name("f"), "downloads")))),
        (format!(r"(?:merge|combine|join)(?: together)? (?P<f>FILE|{THIS})(?: together)?(?: into (?:one|a single|a)(?: (?:pdf|file|document))?)?(?: (?:called|named) (?P<h>[^|]+))?"), |m| {
            rx!(r"\b(?:pdf|scan|photo|picture|image|receipt|file)s?\b", "i").found(m.at(0)).then(|| format!("merge | {} | {}", m.name("f"), m.name("h")))
        }),
        (format!(r"(?:take|extract|pull|save|get|split) (?:out )?pages? (?P<h>\d[\d, to-]*|\d+)(?: out)? (?:of|from) (?P<f>FILE|{THIS})"), |m| Some(format!("pages | {} | {}", m.name("f"), m.name("h")))),
        (format!(r"(?:compare|what(?:'s| is| has)? (?:changed|different) between) (?P<f>FILE) (?:and|with|to|against) (?P<h>FILE|{THIS})"), |m| Some(format!("compare | {} | {}", m.name("f"), m.name("h")))),
        (format!(r"(?:check|verify|double check)(?: that)?(?: the| all the)? (?:totals?|math|numbers|sums?)(?: (?:in|on|of|for) (?P<f>FILE|{THIS}))?"), |m| Some(format!("totals | {}", or(m.name("f"), "this")))),
        (format!(r"(?:put|pull|get|turn|read)(?: the)?(?: table| numbers| info| data)?(?: (?:in|from|on))? (?P<f>FILE|{THIS}) in(?:to|side)? (?:a |an )?(?:new )?(?:spreadsheet|excel(?: file| sheet)?)"), |m| Some(format!("table | {}", m.name("f")))),
        (format!(r"delete (?P<f>{THIS}|(?:the |those )?(?:duplicates|extra copies))"), |m| rx!("duplicat|copies", "i").found(m.name("f")).then(|| "delete | those".into())),
        (format!(r"(?:cut|remove|take|trim|delete|get rid of)(?: out)?(?: all)?(?: of)?(?: the| any)? (?P<h>{SPOTS}(?:(?:,| and)(?: the)? {SPOTS})?)(?: (?:out of|from|in|of|out) (?P<f>{clip}))?"), |m| Some(format!("cut | {} | {}", or(m.name("f"), "latest video"), m.name("h")))),
        (format!(r"(?:cut|remove|take)(?: out)?(?: from)? (?P<a>{TIME}) (?:to|-|until) (?P<b>{TIME}|the end)(?: (?:out of|from|in|of) (?P<f>{clip}))"), |m| Some(format!("cut | {} | {}-{}", m.name("f"), m.name("a"), m.name("b")))),
        (format!(r"(?:cut|remove|take)(?: out)? the (?:part|bit) (?:where|when) (?:i|he|she|they|we) (?:say|says|said) (?P<h>.+?) (?:out of|from|in) (?P<f>{clip})"), |m| Some(format!("cut | {} | {}", m.name("f"), m.name("h")))),
        (format!(r"(?:add|make|create|put|generate|burn)(?: in)?(?: some)? (?:captions?|subtitles?) (?:to|for|on|onto|from) (?P<f>{clip})"), |m| Some(format!("captions | {} | ", m.name("f")))),
        (format!(r"caption (?P<f>{clip})"), |m| Some(format!("captions | {} | ", m.name("f")))),
        (format!(r"(?:make|turn|convert|crop) (?P<f>{clip})(?: in)?(?:to)?(?: an?)? (?:vertical|tiktok|reel|short|9 ?(?:by|x|:) ?16)(?: (?:video|clip))?(?: from (?P<a>{TIME}) (?:to|-) (?P<b>{TIME}))?"), |m| {
            Some(format!("vertical | {} | {}", m.name("f"), if m.has("a") { format!("{}-{}", m.name("a"), m.name("b")) } else { String::new() }))
        }),
        (format!(r"(?:clean up|fix|level|improve|normali[sz]e|enhance)(?: the)? (?:audio|sound|volume|noise|background noise) (?:in|of|on|from) (?P<f>{clip})|remove(?: the)? (?:background )?noise from (?P<g>{clip})"), |m| Some(format!("sound | {}", m.first_of(&["f", "g"])))),
        (format!(r"(?:transcribe|make a transcript of|write out) (?P<f>{clip})"), |m| Some(format!("transcript | {}", m.name("f")))),
        (format!(r"(?:resize|shrink|scale)(?: down)? (?P<f>{pics}) (?:to|by) (?P<h>[\w %]+)"), |m| Some(format!("resize | {} | {}", m.name("f"), m.name("h")))),
        (format!(r"crop (?P<f>{pics}) (?:to|into)(?: an?)? (?P<h>square|portrait|vertical|wide|landscape|\d+ ?(?:by|x|:) ?\d+)s?"), |m| Some(format!("crop | {} | {}", m.name("f"), m.name("h")))),
        (format!(r"(?:remove|cut out|take out|delete)(?: the)? backgrounds? (?:from|of|on|in) (?P<f>{pics})"), |m| Some(format!("cutout | {}", m.name("f")))),
        (r"copy (?:all (?:of )?)?(?:the |this |my )?(?:link|url|address|web address)(?: (?:of|to|for|from) (?:this|the) (?:page|site|website|tab|video))?|copy (?:this|the) (?:page|site|website|tab|video)(?:'?s)? (?:link|url|address)".into(), |_| Some("grabtext | link".into())),
        (r"copy (?:all (?:of )?)?(?:the )?(?:text|words|writing|everything) (?:on|in|from|inside|off) (?:this|the|my) (?P<w>page|site|website|window|tab|article|screen|picture|image|photo|video)|copy (?:the|this) (?:whole|entire) (?P<v>page|window|article)".into(), |m| {
            let pictured = ["screen", "picture", "image", "photo", "video"].contains(&m.name("w"));
            Some(format!("grabtext | {}", if pictured { "screen" } else { "page" }))
        }),
        (r"copy (?:all (?:of )?)?(?:the )?(?:text|words|everything) (?:in|from|inside|of) (?P<f>[^|]+)".into(), |m| Some(m.name("f")).filter(|name| crate::words::a_file(name)).map(|name| format!("grabtext | {name}"))),
        (r"save (?:what i(?:'ve| have)? copied|the copied text|my clipboard|the clipboard)(?: (?:as|to|in|into)(?: a file)?(?: called| named)? (?P<n>[^|]+))?".into(), |m| Some(format!("savetext | {}", m.name("n")))),
        (r"(?:type|retype)(?: out)? (?:what i(?:'ve| have)? copied|the copied text|my clipboard|the clipboard)".into(), |_| Some("typetext".into())),
        (r"(?:count (?:the )?words (?:in|of) |how many words (?:are )?(?:in|is) )(?:what i(?:'ve| have)? copied|the copied text|my clipboard|the clipboard)".into(), |_| Some("fixtext | count".into())),
        (r"(?:in|on) minecraft,? (?P<a>[^|]+)|(?P<b>[^|]+?) (?:in|on) minecraft|(?P<c>stop)(?: playing)? minecraft".into(), |m| crate::minecraft::jobs(m.first_of(&["a", "b", "c"])).map(|jobs| format!("minecraft | {jobs}"))),
        (r"run (?:the |this )?(?:command|terminal command) (?P<c>[^|]+)".into(), |m| Some(format!("command | {}", m.name("c")))),
    ];
    shapes.into_iter().map(|(shape, step)| Said { shape: Re::of(shape.replace("FILE", A_FILE), "i"), step }).collect()
});
