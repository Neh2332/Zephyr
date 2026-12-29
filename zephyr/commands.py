import re
from datetime import datetime
from difflib import SequenceMatcher
from urllib.parse import quote_plus

import alerts
import kit
import memory
import switches
import tongues
from monitors import NAMED, spot_of

POLITE = re.compile(r"^(?:(?:hey |ok |okay )?zephyr\b|please\b|can you\b|could you\b|would you\b|just\b|now\b|okay\b|ok\b|so\b|i want you to\b)\s*|\s*(?:please|for me|thanks|thank you|now)$")
KEYS = {
    "undo": "ctrl+z", "undo that": "ctrl+z", "redo": "ctrl+y", "redo that": "ctrl+y", "save": "ctrl+s", "save this": "ctrl+s", "save it": "ctrl+s",
    "copy": "ctrl+c", "copy that": "ctrl+c", "copy this": "ctrl+c", "cut that": "ctrl+x", "paste": "ctrl+v", "paste it": "ctrl+v", "paste that": "ctrl+v", "select all": "ctrl+a",
    "new tab": "ctrl+t", "open a new tab": "ctrl+t", "next tab": "ctrl+tab", "previous tab": "ctrl+shift+tab", "reopen tab": "ctrl+shift+t", "reopen the last tab": "ctrl+shift+t",
    "close tab": "ctrl+w", "close this tab": "ctrl+w", "close the tab": "ctrl+w", "close this window": "alt+f4", "close the window": "alt+f4", "close this app": "alt+f4", "new window": "ctrl+n",
    "go back": "alt+left", "go forward": "alt+right", "refresh": "f5", "refresh the page": "f5", "refresh this page": "f5", "reload": "f5", "reload the page": "f5",
    "zoom in": "ctrl+plus", "zoom out": "ctrl+minus", "go to the top": "ctrl+home", "scroll to the top": "ctrl+home", "go to the bottom": "ctrl+end", "scroll to the bottom": "ctrl+end",
    "maximize": "win+up", "maximize this": "win+up", "maximize this window": "win+up", "maximize the window": "win+up",
    "snap left": "win+left", "snap right": "win+right", "take a screenshot": "win+shift+s", "open notifications": "win+a", "open the start menu": "win",
    "volume up": "volumeup*5", "turn it up": "volumeup*5", "turn the volume up": "volumeup*5", "turn up the volume": "volumeup*5",
    "volume down": "volumedown*5", "turn it down": "volumedown*5", "turn the volume down": "volumedown*5", "turn down the volume": "volumedown*5",
    "next song": "nexttrack", "skip this song": "nexttrack", "skip": "nexttrack", "previous song": "prevtrack",
    "press enter": "enter", "press escape": "esc", "press tab": "tab", "press space": "space", "press backspace": "backspace",
}
SCROLL = re.compile(r"scroll (up|down)(?: (a little|a bit|a little bit|a lot|more))?")
SCROLL_BY = {"a little": 2, "a bit": 2, "a little bit": 2, "a lot": 15}
CLEAR = {"clear", "clear that", "clear the drawing", "clear the drawings", "clear drawings", "remove the drawings", "hide the drawings"}
SETTINGS = {"open your settings", "open zephyr settings", "open zephyr's settings", "show your settings", "show zephyr settings", "zephyr settings"}
UPDATE = re.compile(r"(?:update|upgrade) (?:yourself|zephyr)(?: to the (?:latest|newest|new) version)?|(?:check for|get|install|download) (?:zephyr|your) updates?|(?:install|get) (?:the |your )?(?:latest|newest|new) version of (?:zephyr|yourself)")
THEME = re.compile(r"(?:make|turn|change|set) (?:the|your) bar (?:to )?(light|dark)")
STOP = {"stop", "cancel", "never mind", "nevermind", "forget it", "stop scrolling"}
AUTO_SCROLL = re.compile(r"\b(?:doom[ -]?scroll(?:ing)?|auto[ -]?scroll(?:ing)?|keep scrolling|scroll (?:continuously|until I (?:say|tell you to) stop))\b", re.I)
WORK = r"(?:whole |entire |current )?(?:test|game|task|quiz|sequence|memory|aim trainer|trainer|pattern|drawing|clicking|typing|scan|scanning|job|work|thing|process|pointer|cursor|mouse|agent)"
HUSH = re.compile(
    r"(?:(?:no|nope|wait|okay|ok|oh|ah|hey|zephyr|please|just|now|alright|all right|dude|bro|yo|can you|could you|can we|you can|you need to|you should|i said|i told you to|i want you to|i need you to|let's|make it|tell it to) )*"
    r"(?:(?:stop|cancel|quit|abort|halt|end)(?: (?:stop|now|please|it|this|that|here|there|right now|right there|right away|immediately|already|for now|zephyr|everything|what you're doing|(?:the|this|that|my) " + WORK + r"(?: (?:test|game|task|thing))?))*"
    r"|stop (?:doing|playing|clicking|typing|drawing|scanning|going|trying|working|moving|testing|running|watching)(?: (?!(?:the |my |this |that )?(?:music|song|video|audio|timer|alarm|reminder|recording|notes|call|movie|podcast)\b)[\w']+){0,6}"
    r"|(?:that's |that is )?enough|never ?mind|forget (?:it|about it)|knock it off|cut it out|don't do (?:that|it|this)(?: anymore)?)(?: please| now)*", re.I)
JOIN = re.compile(r"\s*[.,;!?]+\s+(?:(?:and then|and|then|after that)\s+)?|\s+(?:and then|and|then|after that),?\s+", re.I)
CHANGED_MIND = re.compile(r"\b(?:no wait|wait no|actually no|no actually|no no|scratch that|never ?mind|forget (?:it|that)|on second thought|don't do (?:that|it))\b")
CHAINED = {"volumeup", "volumedown", "volumemute", "playpause", "nexttrack", "prevtrack", "ctrl+t", "ctrl+n", "ctrl+tab", "ctrl+shift+tab", "ctrl+home", "ctrl+end", "ctrl+plus", "ctrl+minus", "f5", "f11", "alt+left", "alt+right", "win+up", "win+left", "win+right", "win+d"}
CALMING = re.compile(r"(?:no|nope|wait|okay|ok|oh|ah|hey|zephyr|please|ugh|dude|bro|yo|\s)*", re.I)
LISTEN_OFF = {"stop listening", "stop listening to me", "don't listen", "turn off listening", "turn listening off", "listening off", "turn off listening mode", "turn listening mode off", "listening mode off", "turn off the mic", "turn off the microphone", "go to sleep"}
YES = r"(?:yes|yeah|yep|yup|sure|ok|okay|do it|do that|go ahead|go for it|send (?:it|that|this|now|the message|the email|the prompt)|send|submit|press it|click it|press enter|run it|post it|delete it|submit it|confirm|absolutely|of course|definitely|sounds good|looks good|that's fine|that's right|correct)"
NO = r"(?:no|nope|nah|don't|do not|dont|cancel|stop|never mind|not yet|don't do it|don't do that|don't send(?: it| that| this)?|don't press it|do not do it|cancel it|cancel that|no way|wait)"
SEND = re.compile(r"(?:(?:yes|yeah|yep|alright|all right|right|cool|perfect|great|good|(?:that|it|this) looks good|looks good|that's (?:good|fine|it)|and|then|go ahead and|go ahead|you can|hit|press|click|tap|zephyr|ok|okay|now|just|please) )*(?:send|submit)(?: (?:it|that|this|(?:the |my |that |this )?(?:message|prompt|email|reply|text|button)))?(?: off)?(?: now)?(?: please)?")
NOT_IT = re.compile(r"\b(?:no|not|nope|nah|neither|none|don't|dont|instead|isn't|rather)\b")
ANSWER = re.compile(rf"(?:(?:uh|um|well|oh|i said|say|click|press|hit|choose|pick|and|please|zephyr|hey) )*(?:(?P<yes>{YES}(?: (?:{YES}|please|thanks|thank you|now|zephyr|and|then))*)|(?P<no>{NO}(?: (?:{NO}|please|thanks|thank you|zephyr))*))")
TASK = r"(?:did|do|just did|were doing|have done|changed|opened)"
UNDO_MINE = re.compile(rf"(?:no )?(?:undo|reverse|revert|take back|put back)(?: (?:everything|all|all of it|all of that|whatever|the (?:last )?thing|the things))?(?: (?:what|that|everything))? you (?:just |last )?{TASK}(?: there| just now)?|(?:undo|reverse|revert)(?: your| the)? last (?:task|action|request|thing(?: you did)?)|(?:undo|reverse) (?:everything|all of that|all of it|the whole thing)|put (?:it|that|everything|things)(?: all)? back (?:the way|how|to how|like) (?:it was|they were|it had been)(?: before)?")
UNDO_THAT = {"undo", "undo that", "undo it", "undo this", "reverse that", "reverse it", "revert that", "revert it", "take that back", "put it back", "put that back", "put everything back"}
PAST_WORK = re.compile(r"(?:open|show|show me|see|view|bring up|pull up) (?:your|zephyr's|zephyr) (?:history|activity|log)|(?:show me|show) (?:what|everything) you(?:'ve| have)? (?:did|done)(?: today| so far)?")
WHAT_NOW = re.compile(r"what did you (?:just )?(?:do|change)(?: just now| there)?|what have you (?:just )?done|what was that you did")
LEAD = re.compile(r"^(?:(?:no|nope|nah|wait|actually|sorry|oh|hang on|hold on|hey|zephyr|whoops|oops|um|uh|well|okay|ok|scratch that|correction|my bad)\b[\s,.!;:-]*)+", re.I)
FIRM_LEAD = re.compile(r"\b(?:no|nope|nah|actually|scratch that|correction)\b", re.I)
AMENDS = re.compile(r"\b(?:i meant|i didn't mean|not that(?: one)?\b(?! (?:good|bad|great|big|hard|long|much|many|i\b))|not this one|not there|wrong (?:one|window|tab|app|file|person|button|page|monitor|screen|field|box|place|link|email|chat|thread|color|colour)|the other (?:one|window|tab|app|file|monitor|screen|button|page|field|box|link|email|chat|thread)|that's (?:not (?:it|right|the one|what i (?:meant|said|wanted|asked))|wrong)|(?:do|use|open|try|make|put|pick|click|choose|send|write|type|call|play|go) .+ instead|instead of|change (?:it|that) to|make (?:it|that) .+)\b", re.I)
RESUMES = re.compile(r"(?:(?:please|okay|ok|zephyr|now|and) )*(?:(?:carry on|continue|keep going|pick up)(?: from)? (?:where|with what) (?:you|we) (?:left off|stopped|were)(?: doing)?|(?:finish|continue|resume)(?: with)? (?:the|that|your|my) (?:last |previous |unfinished )?(?:task|job)|finish what you (?:were doing|started))(?: please)?")
LATER = re.compile(r"^(?:(?:and|also|then|plus|okay|ok) )*(?:also|then|after that|afterwards|next|when (?:you're|you are|that's|it's) (?:done|finished)|once (?:you're|that's|it's) (?:done|finished))\b", re.I)
FINE = re.compile(r"(?:(?:no|nah|nope|oh|yeah|okay|ok|wait|well|actually|sorry) )*(?:problem|problems|worries|thanks|thank you|way|idea|doubt|kidding|biggie|rush|need|seriously|really|(?:that's|it's|this is|that is|it is) (?:fine|okay|ok|good|great|perfect|right|cool|nice|amazing|awesome|all right|alright|it)|i'm (?:good|fine|okay|sorry)|i (?:don't|do not) (?:think so|know|care|mind)|(?:you're|you are) (?:right|good|fine)|my god|my gosh|man|dude|wow|never)(?: .{0,24})?", re.I)
VERBS = "open|close|launch|start|begin|go|click|press|type|write|draft|send|search|google|find|show|play|pause|resume|stop|turn|switch|move|drag|put|make|create|draw|delete|remove|clear|scroll|copy|paste|cut|save|read|reply|respond|answer|tell|ask|remind|set|add|check|look up|look at|look for|pull|bring|do|finish|solve|fill|download|install|book|order|buy|call|email|message|text|mute|unmute|undo|redo|zoom|minimize|maximize|summarize|summarise|translate|explain|take|use|select|pick|choose|change|fix|run|give|help|get|try|keep|continue|rename|sort|count|watch|log|sign|refresh|reload|skip|snooze|cancel|navigate|visit|enter|submit|post|upload|share|describe|calculate|convert|compare|list|focus|snap|resize|remember|forget|let me know|lower|raise"
FILLER = re.compile(r"^(?:(?:um+|uh+|hm+|ugh|man|god|dude|okay|ok|so|well|oh|ah|alright|all right|right|yeah|yes|and|then|also|now|hey|cool|great|perfect|nice|next|go ahead and|let's|quickly|real quick|maybe|first|after that)\b[\s,.!]*)+")
ORDER = re.compile(rf"(?:{VERBS})\b(?! (?:i|we|he|she|they)\b)")
TO_YOU = re.compile(r"\b(?:zephyr|can you|could you|would you|will you|i want you to|i need you to|i'd like you to|you should|you can|are you able to|please)\b")
QUESTION = re.compile(r"(?:what|what's|who|who's|where|where's|when|when's|which|how|how's|is|are|does|do|can|will|did|has|have)\b")
SELF = re.compile(r"\b(?:i|i'm|i'll|i've|i'd|me|my|mine|myself|we|we're|us|our|he|she|him|her|they|them)\b")
MUSING = re.compile(r"(?:let me (?:think|see)(?: (?:about (?:it|this|that)|for a (?:second|minute|sec)|here|now))?|(?:where|what) (?:was|were) (?:i|we)\b.*|what am i (?:doing|even|supposed|looking|saying)\b.*|where did (?:i|we) (?:put|leave|park)\b.*|why (?:did|do|am|would|can't|don't) i\b.*|i (?:wonder|guess|suppose|hate|love|can't believe|swear|was|had|did|thought|went|got|ate|feel|felt|should (?:really |probably )?(?:have|go|get|eat|sleep|stop|start|take|call it))\b.*|i'm (?:so |just |really |kind of |pretty )*(?:tired|hungry|bored|thirsty|confused|losing|dying|starving|exhausted|thinking|not sure|done|good)\b.*|(?:he|she|they|we) (?:said|told|was|were|went|had|did|thought|got)\b.*|(?:that|this|it)(?:'s| is| was) (?:so |really |pretty |kind of |such a |just )*(?:weird|crazy|funny|annoying|insane|ridiculous|interesting|good|great|nice|bad|stupid|wild|hilarious|cool)\b.*)")
RHYMES = {letter: group[0] for group in ("ebcdgptvz", "ajkh", "flmnsx", "iy", "quw") for letter in group}
SPOKEN = {"tea": "t", "tee": "t", "pea": "p", "pee": "p", "bee": "b", "one": "1", "two": "2", "three": "3", "four": "4", "five": "5", "six": "6", "seven": "7", "eight": "8", "nine": "9"}
SOUNDS = ((r"([a-z])\1", r"\1"), ("e$", ""), ("ph", "f"), (r"c(?=[eiy])", "s"), ("ck|[cqg]", "k"), ("x", "ks"), ("z", "s"), ("v", "f"), ("b", "p"), ("d", "t"), ("m", "n"), (r"(?<=.)[hwy]", ""), ("[aeiouhwy]+", "a"))
APP_SLOT = re.compile(r"(\b(?:open|launch|start|switch to|go to|go into|get into|hop into|jump into|pull up|bring up|focus|close|quit|move|drag|put)(?: up)?(?: the| my)? )(.{2,40}?)(?=\s+(?:and|then|from|over|onto|in|on|with|for|app|please|to)\b|[.,!?]|$)", re.I)
SIDE_ITEM = re.compile(r"\b(help|manual|readme|documentation|website|eula|reference|release notes|uninstall|faqs?|samples?|tutorial|setup|tools for|install|license|on the web)\b", re.I)
SCREEN = r"(?: (?P<{}>monitor|screen|display|one))?"
MOVE = re.compile(rf"(?:move|drag|put|send|bring|throw|shift) (?P<what>.+?)(?: (?:that's |that is )?(?:from|on) (?:my |the )?(?P<from>{NAMED}){SCREEN.format('from_shown')})? (?:over )?(?:to|on|onto) (?:my |the )?(?P<to>{NAMED}){SCREEN.format('shown')}")
ME = {"zephyr", "yourself", "myself", "your box", "my box", "box", "bar", "zephyr box", "zephyr bar", "zephyr's box"}
TO_SPOT = re.compile(r"(?:move|put|send|bring|drag|place|shift) (?:the |your |my )?(?P<what>.+?) (?:over |back |down |up |right )?(?:to|into|in|at|on|onto) (?P<spot>.+)")
HOME = {f"{verb} {me} back{end}" for verb in ("move", "put") for me in ("zephyr", "yourself", "the box", "the bar", "the zephyr box") for end in ("", " to the top", " to the top middle")} | {"go back to the top", "reset your position"}
CALL_ON = re.compile(r"(?:(?:turn|switch) on|start|enter|enable|go into|go in|begin)(?: a| the| my)? (?:call|meeting) (?:mode|notes)|(?:turn|switch|put) (?:the )?(?:call|meeting) mode on|(?:call|meeting) mode(?: on)?|(?:start |begin )?(?:take|taking) notes (?:on|for|in|of|during) (?:this|the|my) (?:call|meeting)|(?:listen to|record|note down|transcribe) (?:this|the|my) (?:call|meeting)|i'm (?:in|on|joining) a (?:call|meeting) (?:now )?(?:so )?take notes")
READ_NOTES = re.compile(r"(?:open|show|show me|read|see|view|pull up|bring up|let me (?:see|read))(?: up)? (?:(?:my|the|that|those) )?(?:(?:last|latest|most recent|recent|previous) )?(?:call|meeting)(?:'s)? notes|(?:open|show|show me|read|see|view|pull up|bring up)(?: the| my)? notes (?:from|for|of|on) (?:my|the|that) (?:(?:last|latest|most recent|recent|previous) )?(?:call|meeting)")
CALL_OFF = re.compile(r"(?:(?:turn|switch) off|stop|end|exit|finish|disable|close|leave)(?: the| my| this)? (?:call|meeting) (?:mode|notes)|(?:turn|switch) (?:the )?(?:call|meeting) mode off|(?:call|meeting) mode off|stop (?:taking notes|recording(?: (?:the|this|my) (?:call|meeting))?|listening to the (?:call|meeting))|(?:the |my )?(?:call|meeting)(?: is|'s) (?:over|done|finished)")
MIND = r"master ?mind(?:ing)?"
MIND_ON = re.compile(rf"(?:(?:let's|let us|we're|we are|time to|we should|i want to) (?:start |go )?(?:(?:a|some|the) )?|(?:(?:turn|switch) on|start|enter|enable|go into|begin|open)(?: up)?(?: a| the| our)?(?: new)? ){MIND}(?: (?:mode|session))?(?: together)?|{MIND}(?: (?:mode|session))?(?: on)?|(?:turn|switch) {MIND}(?: mode)? on")
MIND_OFF = re.compile(rf"(?:(?:turn|switch) off|stop|end|exit|finish|close|leave|wrap up|we're done|we are done|that's it for)(?: with)?(?: the| our| this| my)? (?:{MIND}(?: (?:mode|session))?|session)|(?:turn|switch) {MIND}(?: mode)? off|{MIND}(?: mode)? off|(?:the |our |this )?(?:{MIND}(?: session)?|session)(?: is|'s) (?:over|done|finished)")
MIND_NOTES = re.compile(rf"(?:open|show|show me|read|see|view|pull up|bring up)(?: up)?(?: (?:my|the|our|that))?(?: (?:last|latest|most recent|recent|previous))? {MIND}(?: session)?(?:'s)?(?: (?:notes|board))?|(?:open|show|show me|read|see|view|pull up|bring up)(?: the| my| our)? (?:notes|board) (?:from|for|of) (?:my|the|our)(?: (?:last|latest|previous))? {MIND}(?: session)?")
BRIEF = re.compile(rf"(?:make|write|copy|create|get|give|generate|prepare)(?: me| us)? (?:(?:the|my|our) (?:{MIND} )?|(?:a |an )?{MIND} )(?:brief|handoff|hand off)(?: (?:for|from|of) .{{1,40}})?")
TO_ZEPHYR = re.compile(r"(?P<words>\S.*?)\W+(?:zephyr|zepher|zephir|zefir|sephir|xephyr)\W*", re.I | re.S)
CALLED = re.compile(r"\W*(?:(?:hey|ok|okay|yo|hi|so|um|uh)\W+)*(?P<name>zephyrs?|zephyr's|zepher|zephir|zefir|zeffer|zeffir|sephir|sephyr|xephyr|zapher|zephyrus|zephr)\b\W*(?P<rest>.*)", re.I | re.S)
ALERTS = {"what are my reminders", "list my reminders", "show my reminders", "do i have any reminders", "what reminders do i have", "show me my reminders", "read my reminders", "what are my alarms", "what timers do i have"}
FACTS = {"what do you remember", "what do you remember about me", "what do you know about me", "list what you remember", "what have you learned", "what have you learned about me", "what have you picked up about me", "what do you know about how i work"}
FROM_NOW = re.compile(r"(?:from now on|from here on(?: out)?|going forward|in (?:the )?future)\b,? (?!(?:turn|switch|set|change|enable|disable|mute|unmute)\b)(?P<what>.+)", re.I)
SNOOZE = re.compile(r"snooze(?: it| that)?(?: for (?P<length>.+))?|(?:10|ten|5|five) more minutes")
LEFT = re.compile(r"how (?:much (?:time|longer)|long)(?: is| do i have)?(?: left)? on (?:my|the) timer|how (?:much time|long)(?: is| do i have)? left(?: on (?:my|the) timer)?")
CANCEL = re.compile(r"(?:cancel|stop|delete|remove|clear|turn off)(?: (?P<all>all(?: of)?))?(?: my| the)? (?P<sort>timer|alarm|reminder)s?(?: (?:about|for|to) (?P<words>.+))?")
TELL_ME = re.compile(r"(?:tell|let|notify|alert|warn|ping) me(?: know)? (?:when|once|if|as soon as) (?!you\b|you're\b)(?P<rest>.+)")
AGENT_DONE = re.compile(r"(?:(?:the|my|this|that|an|any|one of (?:the|my)|t3 code|t3|claude|codex)\W?s? ?)*(?:agents?|threads?|t3 code|t3|claude|codex)(?: in t3(?: code)?)?(?: is| are|'s)? (?:done|finished|finishes|ready|stops|complete|completes|stopped)(?: working| running)?")
TIME_NOW = {"what time is it", "what's the time", "what is the time", "tell me the time"}
DATE_NOW = {"what day is it", "what's the date", "what is the date", "what's today's date", "what is today's date", "what day is it today", "what's the date today"}
NOISE = {"yeah", "yep", "yes", "no", "nope", "ok", "okay", "hm", "hmm", "mm", "mhm", "uh", "uh huh", "um", "ah", "oh", "wow", "right", "sure", "cool", "nice", "well", "so", "and", "the", "you", "i", "bye", "hey", "hi", "hello", "thanks", "thank you", "zephyr", "hey zephyr", "please", "now", "just"}
SITES = {
    "google": "google.com", "youtube": "youtube.com", "gmail": "mail.google.com", "google maps": "google.com/maps", "google drive": "drive.google.com", "google docs": "docs.google.com",
    "google calendar": "calendar.google.com", "google sheets": "sheets.google.com", "google translate": "translate.google.com", "reddit": "reddit.com", "github": "github.com", "wikipedia": "wikipedia.org",
    "netflix": "netflix.com", "amazon": "amazon.com", "twitter": "x.com", "facebook": "facebook.com", "instagram": "instagram.com", "linkedin": "linkedin.com", "twitch": "twitch.tv", "chatgpt": "chatgpt.com", "claude": "claude.ai",
}
SEARCHES = {
    "google": "google.com/search?q=", "youtube": "youtube.com/results?search_query=", "reddit": "reddit.com/search/?q=", "wikipedia": "wikipedia.org/w/index.php?search=", "github": "github.com/search?q=",
    "google maps": "google.com/maps/search/", "google images": "google.com/search?tbm=isch&q=", "twitch": "twitch.tv/search?term=",
}
BROWSERS = r"(helium|chrome|google chrome|firefox|edge|microsoft edge|brave|opera|vivaldi)"
IN_BROWSER = re.compile(rf"(.+?) (?:in|on|with|using) (?:my )?{BROWSERS}(?: browser)?")
BROWSER_FIRST = re.compile(rf"(?:go to|open|use)(?: up)?(?: my)?(?: (?:web ?)?browser)?(?: called)? {BROWSERS}\b(?: browser)?(?:[^?]{{0,90}}?)\b(?:and|then)(?: then)? ((?:go to|search|google|look up|open)\b.+)")
SITE_NAMES = "|".join(sorted(SEARCHES, key=len, reverse=True))
SEARCH_ON = re.compile(rf"(?:search|look|find)(?: up| for)? (.+?) (?:on|in) ({SITE_NAMES})")
SITE_FIRST = re.compile(rf"(?:(?:go to|open)(?: up)? )?({SITE_NAMES}) and (?:then )?(?:search|look)(?: up| for)? (.+)|search ({SITE_NAMES}) for (.+)")
WEB_SEARCH = re.compile(r"(?:google|search up|look up|search the web for|search the internet for|search google for) (.+)")
VISIT = re.compile(r"(?:go to|open|open up|visit|take me to|pull up|bring up)(?: the)? (.+?)(?: website| site| page)?")
VAGUE = re.compile(r"\b(this|that|these|those|it|its|him|her|them|here|there|screen|selected|highlighted|same|again|above|below|page|tab|window|email|message)\b|\b(?:and|then) (?:then )?(?:open|click|go|send|play|tell|show|find|download|copy|write|type|buy|read|summari[sz]e|give|scroll|press|pick|choose|save|put|add|make|check)\b")
LEAVING = re.compile(r"(?:open|launch|start|go to|go on|go into|switch to|pull up|bring up|search|google|look up)\b")
WEB = re.compile(r"\b(google|youtube|website|browser|reddit|wikipedia|gmail|[\w-]+\.(?:com|ca|org|net|io|ai|gov|edu))\b")


def plain(text):
    said = " ".join(re.sub(r"[^\w\s+'&.-]", " ", text.lower()).split()).strip(" .")
    while True:
        shorter = POLITE.sub("", said).strip(" .")
        if shorter == said or not shorter:
            return said
        said = shorter


QUICK_BUTTONS = {
    "cancel": ("cancel", "cancel autoplay", "cancel auto play", "cancel next video"),
    "skip ad": ("skip ad", "skip ads", "skip advertisement"),
    "skip intro": ("skip intro",),
    "skip recap": ("skip recap",),
    "skip": ("skip", "skip ad", "skip ads", "skip intro", "skip recap"),
    "dismiss": ("dismiss", "dismiss notification"),
    "not now": ("not now", "maybe later"),
    "pause": ("pause", "pause video", "pause playback"),
    "mute": ("mute", "mute video", "mute audio"),
    "close popup": ("close popup", "close pop up", "close notification"),
}


def quick_button(text, partial=False):
    said = re.sub(r"\bnot now\b", "maybe later", called(text) or text, flags=re.I)
    if re.search(r"\b(?:maybe(?! later)|unless|instead|don't|not yet)\b", said, re.I):
        return ""
    said = plain(FILLER.sub("", plain(said)))
    if partial:
        said = re.sub(r" on (?:the |this )?(?:new|next)$", "", said)
    said = re.sub(r"\bskip (?:the )?adds?\b", "skip ad", said)
    said = re.sub(r"\bskip the (ad|ads|intro|recap)\b", r"skip \1", said)
    found = re.fullmatch(r"(?:(?:click|press|tap|hit) (?:on )?(?:the )?)?(.+?)(?: button)?(?: (?:on|for) (?:the |this )?(?:new |next )?(?:video|ad|popup|notification)(?: playing)?)?", said)
    if not found:
        return ""
    name = found[1]
    if not re.match(r"(?:click|press|tap|hit) ", said) and name not in ("skip ad", "skip ads", "skip intro", "skip recap", "cancel autoplay"):
        return ""
    if name in QUICK_BUTTONS:
        return name
    return next((key for key, labels in QUICK_BUTTONS.items() if name in labels), "")


def reading_aloud(text, answer):
    if not answer or called(text) is not None:
        return False
    words = re.findall(r"\w+", text.casefold())
    shown = re.findall(r"\w+", answer.casefold())
    if not words or len(words) == 1 and len(words[0]) < 4:
        return False
    if " " + " ".join(words) + " " in " " + " ".join(shown) + " ":
        return True
    if len(words) < 5:
        return False
    match = SequenceMatcher(None, words, shown, autojunk=False)
    return sum(block.size for block in match.get_matching_blocks()) >= 0.85 * len(words)


def permission_question(text):
    said = plain(FILLER.sub("", plain(text)))
    return bool(re.match(r"(?:when .+ )?why (?:are|do|did|would|must) you\b", said) and re.search(r"\b(?:ask|asking|permission|confirmation|confirm|prompt|prompting)\b", said))


def routine(text):
    if re.search(r"\b(?:maybe|perhaps|don['’]?t|do not|should I|what if)\b", text, re.I):
        return ""
    said = plain(FILLER.sub("", plain(text)))
    if re.search(r"\b(?:don't|don’t|dont|not|never|unless|wait|instead|cancel|why|before|if)\b", said):
        return ""
    if re.match(r"(?:go (?:ahead and )?)?(?:close(?: out)?|delete|remove|shut|get rid of|exit) ", said):
        if re.search(r"\btabs\b", said):
            return "tabs"
        if re.search(r"\btab\b", said) or re.fullmatch(r"(?:close|delete|remove|get rid of) (?:(?:this|that|the) )?one(?: on the (?:left|right)(?: side)?)?", said):
            return "tab"
        if re.search(r"\b(?:window|browser)\b", said):
            return "window"
    if re.match(r"(?:bookmark|add .+ to (?:my )?(?:bookmarks|favorites))\b", said):
        return "bookmark"
    if re.match(r"save\b", said):
        return "save"
    if re.match(r"(?:search|find|look up|google|go to|navigate to|open|visit)\b", said):
        return "navigate"
    return ""


def short_name(app):
    return re.sub(r"\s*\(.*?\)|\s+private browsing$|\s+v?\d+(?:\.\d+)+$", "", app, flags=re.I).strip() or app


def names_to_hear(apps):
    return list(dict.fromkeys(["Zephyr", *(short_name(a) for a in apps if not SIDE_ITEM.search(a))]))


def sound(name):
    name = re.sub(r"\b([a-z])(?=\d|\b)", lambda m: RHYMES.get(m[1], m[1]), name.lower())
    name = re.sub(r"[^a-z0-9]", "", name)
    for spelled, said in SOUNDS:
        name = re.sub(spelled, said, name)
    return name


def sounds_like(name, apps):
    if any(name.lower().strip() in a.lower() for a in apps):
        return ""
    name = " ".join(SPOKEN.get(word, word) for word in name.lower().split())
    name = re.sub(r"\b([a-z]) (?=\d)", r"\1", name)
    flat = re.sub(r"[^a-z0-9]", "", name.lower())
    if len(flat) < 4:
        return ""
    scores = {}
    for app in names_to_hear(apps)[1:]:
        other = re.sub(r"[^a-z0-9]", "", app.lower())
        cut_short = flat != other and (flat.startswith(other) or other.startswith(flat))
        if other and not cut_short and 0.6 < len(flat) / len(other) < 1.7:
            scores[app] = 1.0 if flat == other else (SequenceMatcher(None, flat, other).ratio() + SequenceMatcher(None, sound(name), sound(app)).ratio()) / 2
    ranked = sorted(scores, key=scores.get, reverse=True)
    if not ranked or scores[ranked[0]] < 0.78 or len(ranked) > 1 and scores[ranked[0]] - scores[ranked[1]] < 0.06:
        return ""
    return ranked[0]


def stopping(text):
    if plain(text) == "stop scrolling":
        return ""
    parts = [" ".join(part.split()) for part in re.split(r"[.,!?;:]+(?:\s+|$)|\s+and then\s+|\s+and\s+|\s+then\s+", text.replace("\u2019", "'")) if part.strip()]
    if tongues.stops(text):
        return ""
    first = next((place for place, part in enumerate(parts) if not CALMING.fullmatch(part)), None)
    if first is None:
        return None
    if HUSH.fullmatch(parts[first]):
        rest = [part for part in parts[first:] if not HUSH.fullmatch(part) and not CALMING.fullmatch(part)]
        return ", ".join(rest)
    return "" if HUSH.fullmatch(parts[-1]) else None


def musing(text):
    said = plain(text)
    bare = FILLER.sub("", said)
    return bool(bare) and not re.search(r"\b(?:you|you're|your|zephyr)\b", said) and bool(MUSING.fullmatch(bare)) and not re.search(rf"\b(?:so|and|then|but|said|now|to|guess|suppose|just) (?:please )?(?:{VERBS})\b", bare)


def meant(text):
    said = plain(text)
    bare = FILLER.sub("", said) or said
    if called(text) is not None or TO_YOU.search(text.lower()):
        return "request"
    if musing(text):
        return "talk"
    if ORDER.match(bare) or QUESTION.match(bare) and not SELF.search(bare) or resuming(text) or kit.spoken(text) or routine(text) in ("tab", "tabs", "bookmark"):
        return "request"
    return "maybe"


def correcting(text):
    said = " ".join(text.replace("\u2019", "'").split()).strip(" .!")
    lead = LEAD.match(said)
    rest = said[lead.end():].strip(" ,.!") if lead else said
    if not rest or text.rstrip().endswith("?") and not AMENDS.search(rest) or LATER.match(rest) or FINE.fullmatch(plain(said)) or FINE.fullmatch(plain(rest)) or musing(rest):
        return False
    if AMENDS.search(rest):
        return bool(lead) or len(rest.split()) < 14 and not re.match(r"(?:i|he|she|they|we)\b(?! mean)", rest, re.I)
    return bool(lead) and bool(FIRM_LEAD.search(lead[0]) or ORDER.match(plain(rest))) and len(rest.split()) < 30 and (len(rest.split()) < 5 and not SELF.search(plain(rest)) or bool(ORDER.match(FILLER.sub("", plain(rest)))) or bool(re.match(r"(?:the|not|in|on|to|with|for|from|my|i want|i wanted|i need|i said) ", rest, re.I)))


def resuming(text):
    return bool(RESUMES.fullmatch(plain(text)))


def undoing(text):
    said = plain(text)
    return "mine" if UNDO_MINE.fullmatch(said) else "that" if said in UNDO_THAT else ""


def fix_names(text, apps):
    return APP_SLOT.sub(lambda m: m[1] + (sounds_like(m[2], apps) or m[2]), text)


def verdict(text):
    said = plain(text)
    found = ANSWER.fullmatch(said)
    return tongues.verdict(text) if not found else "yes" if found["yes"] else "no"


def called(text):
    found = CALLED.fullmatch(text)
    return found["rest"].strip() if found else None


def ends_session(text):
    return bool(MIND_OFF.fullmatch(plain(text)))


def picks(text, options):
    said = plain(text)
    words = set(re.findall(r"[a-z0-9']+", said))
    exact = [o for o in options if plain(o) == said]
    if len(words) > 8 or NOT_IT.search(said) and not exact:
        return ""
    held = [o for o in options if plain(o) and re.search(rf"\b{re.escape(plain(o))}\b", said)]
    place = next((n for n, names in enumerate((("first", "one", "1"), ("second", "two", "2"), ("third", "three", "3"), ("fourth", "four", "4"))) if words & set(names) and words <= {*names, "the", "option", "number", "one"}), None)
    if exact or len(held) == 1:
        return (exact or held)[0]
    if place is not None and place < len(options):
        return options[place]
    words = words - {"the", "one", "option", "my", "on"} or words
    scores = [len(words & set(re.findall(r"[a-z0-9']+", plain(o)))) for o in options]
    return options[scores.index(max(scores))] if scores and max(scores) and max(scores) >= len(words) * 0.5 and scores.count(max(scores)) == 1 else ""


def replies(text, about=""):
    if verdict(text) or correcting(text):
        return True
    if musing(text):
        return False
    said = plain(text)
    words, shared = said.split(), long_words(said) & long_words(about)
    return meant(text) == "request" or len(words) < 7 or len(shared) > 1 or bool(NOT_IT.match(said) or re.match(r"(?:i want|i'd|i meant|i mean|both|either|it should|make|just)\b", said))


def long_words(text):
    return {word for word in re.findall(r"[a-z0-9]+", text.lower()) if len(word) > 3}


def still_the_box(text):
    said = plain(FILLER.sub("", LEAD.sub("", plain(text))))
    return re.sub(r"^(?:move|put|bring|shift|drag)(?: (?:it|this|that))?(?: over| back)? (?=(?:to|into|in|at|on|onto) )", "move zephyr ", said)


def leaves_window(text):
    said = plain(text)
    return bool(LEAVING.match(said)), bool(WEB.search(said))


def web_address(said):
    if VAGUE.search(said):
        return None
    found = SITE_FIRST.fullmatch(said)
    if found:
        site, wanted = found[1] or found[3], found[2] or found[4]
        return SEARCHES[site] + quote_plus(wanted), f"Searched {site.title()} for {wanted}"
    found = SEARCH_ON.fullmatch(said)
    if found:
        return SEARCHES[found[2]] + quote_plus(found[1]), f"Searched {found[2].title()} for {found[1]}"
    found = WEB_SEARCH.fullmatch(said)
    if found:
        return SEARCHES["google"] + quote_plus(found[1]), f"Searched Google for {found[1]}"
    found = VISIT.fullmatch(said)
    if found:
        site = SITES.get(found[1]) or (found[1] if re.fullmatch(r"(?:[a-z0-9-]+\.)+[a-z]{2,}", found[1]) else "")
        if site:
            return site, f"Opened {found[1]}"
    return None


def move(said):
    found = MOVE.fullmatch(said)
    if not found or not (found["shown"] or found["from_shown"]):
        return None
    what = re.sub(r"^(?:the|my|a|all my|all the) |(?: (?:window|app|application|program))$", "", found["what"]).strip()
    if what in ME:
        return "place", found["to"], "Moved"
    if re.fullmatch(r"(?:all|everything|(?:all )?(?:windows|apps|applications|programs)|all of (?:them|it))(?: (?:windows|apps|applications))?", what):
        what = "all"
    elif re.fullmatch(r"this|it|that|this one|that one|(?:this|that) (?:window|app|application)", what):
        what = "this"
    return "steps", [f"move {what}{' from ' + found['from'] if found['from'] else ''} to {found['to']}"], "Moved"


def web(said):
    browser, rest = "", said
    first = BROWSER_FIRST.fullmatch(said)
    if first:
        browser, rest = first[1], first[2]
    last = IN_BROWSER.fullmatch(rest)
    if last:
        rest, browser = last[1], last[2]
    found = web_address(rest)
    if not found:
        return None
    return "steps", [f"open https://{found[0]}" + (f" in {browser}" if browser else "")], found[1]


def clauses(text):
    parts, at = [], 0
    for join in JOIN.finditer(text):
        rest = plain(text[join.end():])
        said = plain(text[at:join.start()])
        if said and said not in NOISE and rest and (re.search(r"then|after that", join[0], re.I) or ORDER.match(FILLER.sub("", rest) or rest)):
            parts.append(text[at:join.start()].strip())
            at = join.end()
    return [part for part in [*parts, text[at:].strip()] if part]


def changed_mind(text):
    said = " ".join(re.sub(r"[^\w\s']", " ", text.lower().replace("\u2019", "'")).split())
    return bool(CHANGED_MIND.search(said) or AMENDS.search(said))


def early(text, apps):
    found = match(text, apps)
    if not found or found[0] != "steps":
        return None
    safe = all(step.startswith(("open ", "move ", "scroll ", "key volume", "mute", "unmute")) and "://" not in step for step in found[1])
    return found[1] if safe else None


def simple(text, apps):
    steps = early(text, apps)
    return bool(steps) and not any(step.startswith("move ") for step in steps)


def chain(parts, apps):
    steps, replies = [], []
    for place, part in enumerate(parts):
        found = match(part, apps)
        if not found or found[0] != "steps":
            return None
        web_page = any("://" in step for step in found[1])
        if "send" in found[1] or web_page and place < len(parts) - 1 or any(step.startswith("key ") and step[4:] not in CHAINED for step in found[1]):
            return None
        steps += found[1]
        replies += [found[2]] if found[2] not in (*replies, "Done") else []
    return ("steps", steps, ", ".join([reply if not place else reply[0].lower() + reply[1:] for place, reply in enumerate(replies)]) or "Done") if steps else None


def match(text, apps):
    said = plain(text)
    if said in STOP or stopping(text) == "":
        return "nothing", None, "Okay"
    if said in CLEAR:
        return "clear", None, "Cleared"
    if AUTO_SCROLL.fullmatch(said.removeprefix("start ")):
        return "steps", ["autoscroll"], "Stopped scrolling"
    if said in HOME:
        return "place", "", "Back at the top"
    spot = TO_SPOT.fullmatch(plain(FILLER.sub("", LEAD.sub("", said))))
    if spot and spot["what"] in ME and (where := spot_of(spot["spot"])):
        return "place", where, "Moved"
    if SEND.fullmatch(said):
        return "steps", ["send"], "Sent"
    if CALL_ON.fullmatch(said):
        return "call", True, "Call mode is on"
    if CALL_OFF.fullmatch(said):
        return "call", False, "Call ended"
    if MIND_ON.fullmatch(said):
        return "mind", True, "Masterminding is on"
    if MIND_OFF.fullmatch(said) and re.search(MIND, said):
        return "mind", False, "Masterminding ended"
    if MIND_NOTES.fullmatch(said):
        return "notes", "mastermind", "Opened your masterminding notes"
    if BRIEF.fullmatch(said):
        return "brief", None, "Getting your brief"
    if READ_NOTES.fullmatch(said):
        return "notes", "call", "Opened your call notes"
    if PAST_WORK.fullmatch(said):
        return "history", None, "Opened your history"
    if WHAT_NOW.fullmatch(said):
        return "did", None, ""
    if said in ALERTS:
        return "alerts", None, ""
    if said in FACTS:
        return "facts", None, ""
    if said in TIME_NOW:
        return "say", None, f"It's {datetime.now().strftime('%I:%M %p').lstrip('0')}"
    if said in DATE_NOW:
        return "say", None, f"It's {datetime.now():%A, %B} {datetime.now().day}"
    if said and LEFT.fullmatch(said):
        return "left", None, ""
    if SNOOZE.fullmatch(said):
        return "snooze", SNOOZE.fullmatch(said)["length"] or said, ""
    cancel = CANCEL.fullmatch(said)
    if cancel:
        return "cancel", (cancel["sort"], bool(cancel["all"]), cancel["words"] or ""), ""
    waiting = TELL_ME.fullmatch(said)
    if waiting and AGENT_DONE.fullmatch(waiting["rest"]):
        return "agent", None, ""
    alert = alerts.spoken(text)
    if alert:
        return "alert", alert, alerts.confirm(alert)
    rule = FROM_NOW.fullmatch(FILLER.sub("", said))
    if rule and re.match(rf"(?:please )?(?:always|never|don't|do not|when i|if i|{VERBS})\b", rule["what"]) and len(said.split()) < 25:
        return "rule", text, "Got it. I'll do that from now on"
    if said.endswith(("routine", "writing style", "how i write")) and (step := kit.spoken(text)):
        return "steps", [step], "Done"
    fact = memory.spoken(text)
    if fact:
        return fact[0], fact[1], ""
    if UPDATE.fullmatch(said):
        return "getupdate", None, "Checking for a new version"
    if said in SETTINGS:
        return "settings", None, "Opened my settings"
    if flip := switches.spoken(said):
        return "steps", [flip[0]], flip[1]
    if said in KEYS:
        combo, _, times = KEYS[said].partition("*")
        return "steps", [f"key {combo}"] * int(times or 1), "Done"
    theme = THEME.fullmatch(said)
    if theme:
        return "theme", theme[1].capitalize(), f"The bar is {theme[1]} now"
    scroll = SCROLL.fullmatch(said)
    if scroll:
        return "steps", [f"scroll {SCROLL_BY.get(scroll[2], 6) * (1 if scroll[1] == 'down' else -1)}"], "Done"
    opened = re.fullmatch(r"(?:open|launch|start|switch to|go to|pull up|bring up)(?: up)?(?: the| my)? (.+?)(?: app)?", said)
    if opened:
        same = [a for a in apps if plain(short_name(a)) == opened[1]]
        name = next((a for a in apps if plain(a) == opened[1]), same[0] if len(same) == 1 else None)
        if name:
            return "steps", [f"open {name}"], f"Opened {short_name(name)}"
    if step := kit.spoken(text):
        return "steps", [step], "Done"
    return move(said) or web(said)
