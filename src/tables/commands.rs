use crate::re::Re;

pub static POLITE: Re = Re::new(r"^(?:(?:hey |ok |okay )?zephyr\b|please\b|can you\b|could you\b|would you\b|just\b|now\b|okay\b|ok\b|so\b|i want you to\b)\s*|\s*(?:please|for me|thanks|thank you|now)$", "");
pub static VOLUME: Re = Re::new(r"(?:(?:set|put|turn|change|make|bring) )?(?:the |my )?(?:pc |computer |system )?volume(?: up| down)?(?: to| at)? (?P<a>\d{1,3}|half|max|maximum|full)(?: ?percent)?|(?P<b>half|max|maximum|full) volume", "");
pub static KEYS: &'static [(&'static str, &'static str)] = &[
    ("undo", "ctrl+z"),
    ("undo that", "ctrl+z"),
    ("redo", "ctrl+y"),
    ("redo that", "ctrl+y"),
    ("save", "ctrl+s"),
    ("save this", "ctrl+s"),
    ("save it", "ctrl+s"),
    ("copy", "ctrl+c"),
    ("copy that", "ctrl+c"),
    ("copy this", "ctrl+c"),
    ("cut that", "ctrl+x"),
    ("paste", "ctrl+v"),
    ("paste it", "ctrl+v"),
    ("paste that", "ctrl+v"),
    ("select all", "ctrl+a"),
    ("new tab", "ctrl+t"),
    ("open a new tab", "ctrl+t"),
    ("next tab", "ctrl+tab"),
    ("previous tab", "ctrl+shift+tab"),
    ("reopen tab", "ctrl+shift+t"),
    ("reopen the last tab", "ctrl+shift+t"),
    ("close tab", "ctrl+w"),
    ("close this tab", "ctrl+w"),
    ("close the tab", "ctrl+w"),
    ("close this window", "alt+f4"),
    ("close the window", "alt+f4"),
    ("close this app", "alt+f4"),
    ("new window", "ctrl+n"),
    ("go back", "alt+left"),
    ("go forward", "alt+right"),
    ("refresh", "f5"),
    ("refresh the page", "f5"),
    ("refresh this page", "f5"),
    ("reload", "f5"),
    ("reload the page", "f5"),
    ("zoom in", "ctrl+plus"),
    ("zoom out", "ctrl+minus"),
    ("go to the top", "ctrl+home"),
    ("scroll to the top", "ctrl+home"),
    ("go to the bottom", "ctrl+end"),
    ("scroll to the bottom", "ctrl+end"),
    ("maximize", "win+up"),
    ("maximize this", "win+up"),
    ("maximize this window", "win+up"),
    ("maximize the window", "win+up"),
    ("snap left", "win+left"),
    ("snap right", "win+right"),
    ("take a screenshot", "win+shift+s"),
    ("open notifications", "win+a"),
    ("open the start menu", "win"),
    ("volume up", "volumeup*5"),
    ("turn it up", "volumeup*5"),
    ("turn the volume up", "volumeup*5"),
    ("turn up the volume", "volumeup*5"),
    ("volume down", "volumedown*5"),
    ("turn it down", "volumedown*5"),
    ("turn the volume down", "volumedown*5"),
    ("turn down the volume", "volumedown*5"),
    ("next song", "nexttrack"),
    ("skip this song", "nexttrack"),
    ("skip", "nexttrack"),
    ("previous song", "prevtrack"),
    ("press enter", "enter"),
    ("press escape", "esc"),
    ("press tab", "tab"),
    ("press space", "space"),
    ("press backspace", "backspace"),
];
pub static SCROLL: Re = Re::new("scroll (up|down)(?: (a little|a bit|a little bit|a lot|more))?", "");
pub static SCROLL_BY: &'static [(&'static str, i64)] = &[
    ("a little", 2),
    ("a bit", 2),
    ("a little bit", 2),
    ("a lot", 15),
];
pub static CLEAR: &'static [&'static str] = &["clear", "clear drawings", "clear that", "clear the drawing", "clear the drawings", "hide the drawings", "remove the drawings"];
pub static SETTINGS: &'static [&'static str] = &["open your settings", "open zephyr settings", "open zephyr's settings", "show your settings", "show zephyr settings", "zephyr settings"];
pub static UPDATE: Re = Re::new("(?:update|upgrade) (?:yourself|zephyr)(?: to the (?:latest|newest|new) version)?|(?:check for|get|install|download) (?:zephyr|your) updates?|(?:install|get) (?:the |your )?(?:latest|newest|new) version of (?:zephyr|yourself)", "");
pub static THEME: Re = Re::new("(?:make|turn|change|set) (?:the|your) bar (?:to )?(light|dark)", "");
pub static STOP: &'static [&'static str] = &["cancel", "forget it", "never mind", "nevermind", "stop", "stop scrolling"];
pub static AUTO_SCROLL: Re = Re::new(r"\b(?:doom[ -]?scroll(?:ing)?|auto[ -]?scroll(?:ing)?|keep scrolling|scroll (?:continuously|until I (?:say|tell you to) stop))\b", "i");
pub static WORK: &'static str = "(?:whole |entire |current )?(?:test|game|task|quiz|sequence|memory|aim trainer|trainer|pattern|drawing|clicking|typing|scan|scanning|job|work|thing|process|pointer|cursor|mouse|agent)";
pub static HUSH: Re = Re::new(r"(?:(?:no|nope|wait|okay|ok|oh|ah|hey|zephyr|please|just|now|alright|all right|dude|bro|yo|can you|could you|can we|you can|you need to|you should|i said|i told you to|i want you to|i need you to|let's|make it|tell it to) )*(?:(?:stop|cancel|quit|abort|halt|end)(?: (?:stop|now|please|it|this|that|here|there|right now|right there|right away|immediately|already|for now|zephyr|everything|what you're doing|(?:the|this|that|my) (?:whole |entire |current )?(?:test|game|task|quiz|sequence|memory|aim trainer|trainer|pattern|drawing|clicking|typing|scan|scanning|job|work|thing|process|pointer|cursor|mouse|agent)(?: (?:test|game|task|thing))?))*|stop (?:doing|playing|clicking|typing|drawing|scanning|going|trying|working|moving|testing|running|watching)(?: (?!(?:the |my |this |that )?(?:music|song|video|audio|timer|alarm|reminder|recording|notes|call|movie|podcast)\b)[\w']+){0,6}|(?:that's |that is )?enough|never ?mind|forget (?:it|about it)|knock it off|cut it out|don't do (?:that|it|this)(?: anymore)?)(?: please| now)*", "i");
pub static JOIN: Re = Re::new(r"\s*[.,;!?]+\s+(?:(?:and then|and|then|after that)\s+)?|\s+(?:and then|and|then|after that),?\s+", "i");
pub static CHANGED_MIND: Re = Re::new(r"\b(?:no wait|wait no|actually no|no actually|no no|scratch that|never ?mind|forget (?:it|that)|on second thought|don't do (?:that|it))\b", "");
pub static CHAINED: &'static [&'static str] = &["alt+left", "alt+right", "ctrl+end", "ctrl+home", "ctrl+minus", "ctrl+n", "ctrl+plus", "ctrl+shift+tab", "ctrl+t", "ctrl+tab", "f11", "f5", "nexttrack", "playpause", "prevtrack", "volumedown", "volumemute", "volumeup", "win+d", "win+left", "win+right", "win+up"];
pub static CALMING: Re = Re::new(r"(?:no|nope|wait|okay|ok|oh|ah|hey|zephyr|please|ugh|dude|bro|yo|\s)*", "i");
pub static LISTEN_OFF: &'static [&'static str] = &["don't listen", "go to sleep", "listening mode off", "listening off", "stop listening", "stop listening to me", "turn listening mode off", "turn listening off", "turn off listening", "turn off listening mode", "turn off the mic", "turn off the microphone"];
pub static YES: &'static str = "(?:yes|yeah|yep|yup|sure|ok|okay|do it|do that|go ahead|go for it|send (?:it|that|this|now|the message|the email|the prompt)|send|submit|press it|click it|press enter|run it|post it|delete it|submit it|confirm|absolutely|of course|definitely|sounds good|looks good|that's fine|that's right|correct)";
pub static NO: &'static str = "(?:no|nope|nah|don't|do not|dont|cancel|stop|never mind|not yet|don't do it|don't do that|don't send(?: it| that| this)?|don't press it|do not do it|cancel it|cancel that|no way|wait)";
pub static SEND: Re = Re::new("(?:(?:yes|yeah|yep|yo|bro|dude|no|so|alright|all right|right|cool|perfect|great|good|(?:that|it|this) looks good|looks good|that's (?:good|fine|it)|and|then|go ahead and|go ahead|you can|hit|press|click|tap|zephyr|ok|okay|now|just|please) )*(?:send|submit)(?: (?:it|that|this|(?:the |my |that |this )?(?:message|prompt|email|reply|text|button)))?(?: off)?(?: now)?(?: please)?", "");
pub static NAG: Re = Re::new(r"(?:but |bro |dude |like )*(?:why (?:(?:did|do|are|have|would|wo)n'?t you|(?:did|do|are|have) you not)|you did(?:n'?t| not)) (?:just )?(?:send|sent|sending|submit|submitted)(?: (?:it|that|this|(?:the |my )?(?:message|prompt|email|text)))?(?: bro| dude| man)?", "");
pub static NOT_IT: Re = Re::new(r"\b(?:no|not|nope|nah|neither|none|don't|dont|instead|isn't|rather)\b", "");
pub static ANSWER: Re = Re::new("(?:(?:uh|um|well|oh|i said|say|click|press|hit|choose|pick|and|please|zephyr|hey) )*(?:(?P<yes>(?:yes|yeah|yep|yup|sure|ok|okay|do it|do that|go ahead|go for it|send (?:it|that|this|now|the message|the email|the prompt)|send|submit|press it|click it|press enter|run it|post it|delete it|submit it|confirm|absolutely|of course|definitely|sounds good|looks good|that's fine|that's right|correct)(?: (?:(?:yes|yeah|yep|yup|sure|ok|okay|do it|do that|go ahead|go for it|send (?:it|that|this|now|the message|the email|the prompt)|send|submit|press it|click it|press enter|run it|post it|delete it|submit it|confirm|absolutely|of course|definitely|sounds good|looks good|that's fine|that's right|correct)|please|thanks|thank you|now|zephyr|and|then))*)|(?P<no>(?:no|nope|nah|don't|do not|dont|cancel|stop|never mind|not yet|don't do it|don't do that|don't send(?: it| that| this)?|don't press it|do not do it|cancel it|cancel that|no way|wait)(?: (?:(?:no|nope|nah|don't|do not|dont|cancel|stop|never mind|not yet|don't do it|don't do that|don't send(?: it| that| this)?|don't press it|do not do it|cancel it|cancel that|no way|wait)|please|thanks|thank you|zephyr))*))", "");
pub static TASK: &'static str = "(?:did|do|just did|were doing|have done|changed|opened)";
pub static UNDO_MINE: Re = Re::new("(?:no )?(?:undo|reverse|revert|take back|put back)(?: (?:everything|all|all of it|all of that|whatever|the (?:last )?thing|the things))?(?: (?:what|that|everything))? you (?:just |last )?(?:did|do|just did|were doing|have done|changed|opened)(?: there| just now)?|(?:undo|reverse|revert)(?: your| the)? last (?:task|action|request|thing(?: you did)?)|(?:undo|reverse) (?:everything|all of that|all of it|the whole thing)|put (?:it|that|everything|things)(?: all)? back (?:the way|how|to how|like) (?:it was|they were|it had been)(?: before)?", "");
pub static UNDO_THAT: &'static [&'static str] = &["put everything back", "put it back", "put that back", "reverse it", "reverse that", "revert it", "revert that", "take that back", "undo", "undo it", "undo that", "undo this"];
pub static PAST_WORK: Re = Re::new("(?:open|show|show me|see|view|bring up|pull up) (?:your|zephyr's|zephyr) (?:history|activity|log)|(?:show me|show) (?:what|everything) you(?:'ve| have)? (?:did|done)(?: today| so far)?", "");
pub static WHAT_NOW: Re = Re::new("what did you (?:just )?(?:do|change)(?: just now| there)?|what have you (?:just )?done|what was that you did", "");
pub static LEAD: Re = Re::new(r"^(?:(?:no|nope|nah|wait|actually|sorry|oh|hang on|hold on|hey|zephyr|whoops|oops|um|uh|well|okay|ok|scratch that|correction|my bad)\b[\s,.!;:-]*)+", "i");
pub static FIRM_LEAD: Re = Re::new(r"\b(?:no|nope|nah|actually|scratch that|correction)\b", "i");
pub static AMENDS: Re = Re::new(r"\b(?:i meant|i didn't mean|not that(?: one)?\b(?! (?:good|bad|great|big|hard|long|much|many|i\b))|not this one|not there|wrong (?:one|window|tab|app|file|person|button|page|monitor|screen|field|box|place|link|email|chat|thread|color|colour)|the other (?:one|window|tab|app|file|monitor|screen|button|page|field|box|link|email|chat|thread)|that's (?:not (?:it|right|the one|what i (?:meant|said|wanted|asked))|wrong)|(?:do|use|open|try|make|put|pick|click|choose|send|write|type|call|play|go) .+ instead|instead of|change (?:it|that) to|make (?:it|that) .+)\b", "i");
pub static RESUMES: Re = Re::new("(?:(?:please|okay|ok|zephyr|now|and) )*(?:(?:carry on|continue|keep going|pick up)(?: from)? (?:where|with what) (?:you|we) (?:left off|stopped|were)(?: doing)?|(?:finish|continue|resume)(?: with)? (?:the|that|your|my) (?:last |previous |unfinished )?(?:task|job)|finish what you (?:were doing|started))(?: please)?", "");
pub static LATER: Re = Re::new(r"^(?:(?:and|also|then|plus|okay|ok) )*(?:also|then|after that|afterwards|next|when (?:you're|you are|that's|it's) (?:done|finished)|once (?:you're|that's|it's) (?:done|finished))\b", "i");
pub static FINE: Re = Re::new("(?:(?:no|nah|nope|oh|yeah|okay|ok|wait|well|actually|sorry) )*(?:problem|problems|worries|thanks|thank you|way|idea|doubt|kidding|biggie|rush|need|seriously|really|(?:that's|it's|this is|that is|it is) (?:fine|okay|ok|good|great|perfect|right|cool|nice|amazing|awesome|all right|alright|it)|i'm (?:good|fine|okay|sorry)|i (?:don't|do not) (?:think so|know|care|mind)|(?:you're|you are) (?:right|good|fine)|my god|my gosh|man|dude|wow|never)(?: .{0,24})?", "i");
pub static VERBS: &'static str = "open|close|launch|start|begin|go|click|press|type|write|draft|send|search|google|find|show|play|pause|resume|stop|turn|switch|move|drag|put|make|create|draw|delete|remove|clear|scroll|copy|paste|cut|save|read|reply|respond|answer|tell|ask|remind|set|add|check|look up|look at|look for|pull|bring|do|finish|solve|fill|download|install|book|order|buy|call|email|message|text|mute|unmute|undo|redo|zoom|minimize|maximize|summarize|summarise|translate|explain|take|use|select|pick|choose|change|fix|run|give|help|get|try|keep|continue|rename|sort|count|watch|log|sign|refresh|reload|skip|snooze|cancel|navigate|visit|enter|submit|post|upload|share|describe|calculate|convert|compare|list|focus|snap|resize|remember|forget|let me know|lower|raise";
pub static FILLER: Re = Re::new(r"^(?:(?:um+|uh+|hm+|ugh|man|god|dude|okay|ok|so|well|oh|ah|alright|all right|right|yeah|yes|and|then|also|now|hey|cool|great|perfect|nice|next|go ahead and|let's|quickly|real quick|maybe|first|after that)\b[\s,.!]*)+", "");
pub static ORDER: Re = Re::new(r"(?:open|close|launch|start|begin|go|click|press|type|write|draft|send|search|google|find|show|play|pause|resume|stop|turn|switch|move|drag|put|make|create|draw|delete|remove|clear|scroll|copy|paste|cut|save|read|reply|respond|answer|tell|ask|remind|set|add|check|look up|look at|look for|pull|bring|do|finish|solve|fill|download|install|book|order|buy|call|email|message|text|mute|unmute|undo|redo|zoom|minimize|maximize|summarize|summarise|translate|explain|take|use|select|pick|choose|change|fix|run|give|help|get|try|keep|continue|rename|sort|count|watch|log|sign|refresh|reload|skip|snooze|cancel|navigate|visit|enter|submit|post|upload|share|describe|calculate|convert|compare|list|focus|snap|resize|remember|forget|let me know|lower|raise)\b(?! (?:i|we|he|she|they)\b)", "");
pub static TO_YOU: Re = Re::new(r"\b(?:zephyr|can you|could you|would you|will you|i want you to|i need you to|i'd like you to|you should|you can|are you able to|please)\b", "");
pub static QUESTION: Re = Re::new(r"(?:what|what's|who|who's|where|where's|when|when's|which|how|how's|is|are|does|do|can|will|did|has|have)\b", "");
pub static SELF: Re = Re::new(r"\b(?:i|i'm|i'll|i've|i'd|me|my|mine|myself|we|we're|us|our|he|she|him|her|they|them)\b", "");
pub static MUSING: Re = Re::new(r"(?:let me (?:think|see)(?: (?:about (?:it|this|that)|for a (?:second|minute|sec)|here|now))?|(?:where|what) (?:was|were) (?:i|we)\b.*|what am i (?:doing|even|supposed|looking|saying)\b.*|where did (?:i|we) (?:put|leave|park)\b.*|why (?:did|do|am|would|can't|don't) i\b.*|i (?:wonder|guess|suppose|hate|love|can't believe|swear|was|had|did|thought|went|got|ate|feel|felt|should (?:really |probably )?(?:have|go|get|eat|sleep|stop|start|take|call it))\b.*|i'm (?:so |just |really |kind of |pretty )*(?:tired|hungry|bored|thirsty|confused|losing|dying|starving|exhausted|thinking|not sure|done|good)\b.*|(?:he|she|they|we) (?:said|told|was|were|went|had|did|thought|got)\b.*|(?:that|this|it)(?:'s| is| was) (?:so |really |pretty |kind of |such a |just )*(?:weird|crazy|funny|annoying|insane|ridiculous|interesting|good|great|nice|bad|stupid|wild|hilarious|cool)\b.*)", "");
pub static RHYMES: &'static [(&'static str, &'static str)] = &[
    ("e", "e"),
    ("b", "e"),
    ("c", "e"),
    ("d", "e"),
    ("g", "e"),
    ("p", "e"),
    ("t", "e"),
    ("v", "e"),
    ("z", "e"),
    ("a", "a"),
    ("j", "a"),
    ("k", "a"),
    ("h", "a"),
    ("f", "f"),
    ("l", "f"),
    ("m", "f"),
    ("n", "f"),
    ("s", "f"),
    ("x", "f"),
    ("i", "i"),
    ("y", "i"),
    ("q", "q"),
    ("u", "q"),
    ("w", "q"),
];
pub static SPOKEN: &'static [(&'static str, &'static str)] = &[
    ("tea", "t"),
    ("tee", "t"),
    ("pea", "p"),
    ("pee", "p"),
    ("bee", "b"),
    ("one", "1"),
    ("two", "2"),
    ("three", "3"),
    ("four", "4"),
    ("five", "5"),
    ("six", "6"),
    ("seven", "7"),
    ("eight", "8"),
    ("nine", "9"),
];
pub static SOUNDS: &'static [&'static [&'static str]] = &[&[r"([a-z])\1", r"\1"], &["e$", ""], &["ph", "f"], &["c(?=[eiy])", "s"], &["ck|[cqg]", "k"], &["x", "ks"], &["z", "s"], &["v", "f"], &["b", "p"], &["d", "t"], &["m", "n"], &["(?<=.)[hwy]", ""], &["[aeiouhwy]+", "a"]];
pub static APP_SLOT: Re = Re::new(r"(\b(?:open|launch|start|switch to|go to|go into|get into|hop into|jump into|pull up|bring up|focus|close|quit|move|drag|put)(?: up)?(?: the| my)? )(.{2,40}?)(?=\s+(?:and|then|from|over|onto|in|on|with|for|app|please|to)\b|[.,!?]|$)", "i");
pub static SIDE_ITEM: Re = Re::new(r"\b(help|manual|readme|documentation|website|eula|reference|release notes|uninstall|faqs?|samples?|tutorial|setup|tools for|install|license|on the web)\b", "i");
pub static SCREEN: &'static str = "(?: (?P<{}>monitor|screen|display|one))?";
pub static MOVE: Re = Re::new("(?:move|drag|put|send|bring|throw|shift) (?P<what>.+?)(?: (?:that's |that is )?(?:from|on) (?:my |the )?(?P<from>(?:non[- ]?main|not main|secondary|second|other|side|main|primary|left|right))(?: (?P<from_shown>monitor|screen|display|one))?)? (?:over )?(?:to|on|onto) (?:my |the )?(?P<to>(?:non[- ]?main|not main|secondary|second|other|side|main|primary|left|right))(?: (?P<shown>monitor|screen|display|one))?", "");
pub static ME: &'static [&'static str] = &["bar", "box", "my box", "myself", "your box", "yourself", "zephyr", "zephyr bar", "zephyr box", "zephyr's box"];
pub static TO_SPOT: Re = Re::new("(?:move|put|send|bring|drag|place|shift) (?:the |your |my )?(?P<what>.+?) (?:over |back |down |up |right )?(?:to|into|in|at|on|onto) (?P<spot>.+)", "");
pub static HOME: &'static [&'static str] = &["go back to the top", "move the bar back", "move the bar back to the top", "move the bar back to the top middle", "move the box back", "move the box back to the top", "move the box back to the top middle", "move the zephyr box back", "move the zephyr box back to the top", "move the zephyr box back to the top middle", "move yourself back", "move yourself back to the top", "move yourself back to the top middle", "move zephyr back", "move zephyr back to the top", "move zephyr back to the top middle", "put the bar back", "put the bar back to the top", "put the bar back to the top middle", "put the box back", "put the box back to the top", "put the box back to the top middle", "put the zephyr box back", "put the zephyr box back to the top", "put the zephyr box back to the top middle", "put yourself back", "put yourself back to the top", "put yourself back to the top middle", "put zephyr back", "put zephyr back to the top", "put zephyr back to the top middle", "reset your position"];
pub static CALL_ON: Re = Re::new("(?:(?:turn|switch) on|start|enter|enable|go into|go in|begin)(?: a| the| my)? (?:call|meeting) (?:mode|notes)|(?:turn|switch|put) (?:the )?(?:call|meeting) mode on|(?:call|meeting) mode(?: on)?|(?:start |begin )?(?:take|taking) notes (?:on|for|in|of|during) (?:this|the|my) (?:call|meeting)|(?:listen to|record|note down|transcribe) (?:this|the|my) (?:call|meeting)|i'm (?:in|on|joining) a (?:call|meeting) (?:now )?(?:so )?take notes", "");
pub static READ_NOTES: Re = Re::new("(?:open|show|show me|read|see|view|pull up|bring up|let me (?:see|read))(?: up)? (?:(?:my|the|that|those) )?(?:(?:last|latest|most recent|recent|previous) )?(?:call|meeting)(?:'s)? notes|(?:open|show|show me|read|see|view|pull up|bring up)(?: the| my)? notes (?:from|for|of|on) (?:my|the|that) (?:(?:last|latest|most recent|recent|previous) )?(?:call|meeting)", "");
pub static CALL_OFF: Re = Re::new("(?:(?:turn|switch) off|stop|end|exit|finish|disable|close|leave)(?: the| my| this)? (?:call|meeting) (?:mode|notes)|(?:turn|switch) (?:the )?(?:call|meeting) mode off|(?:call|meeting) mode off|stop (?:taking notes|recording(?: (?:the|this|my) (?:call|meeting))?|listening to the (?:call|meeting))|(?:the |my )?(?:call|meeting)(?: is|'s) (?:over|done|finished)", "");
pub static MIND: &'static str = "master ?mind(?:ing)?";
pub static MIND_ON: Re = Re::new("(?:(?:let's|let us|we're|we are|time to|we should|i want to) (?:start |go )?(?:(?:a|some|the) )?|(?:(?:turn|switch) on|start|enter|enable|go into|begin|open)(?: up)?(?: a| the| our)?(?: new)? )master ?mind(?:ing)?(?: (?:mode|session))?(?: together)?|master ?mind(?:ing)?(?: (?:mode|session))?(?: on)?|(?:turn|switch) master ?mind(?:ing)?(?: mode)? on", "");
pub static MIND_OFF: Re = Re::new("(?:(?:turn|switch) off|stop|end|exit|finish|close|leave|wrap up|we're done|we are done|that's it for)(?: with)?(?: the| our| this| my)? (?:master ?mind(?:ing)?(?: (?:mode|session))?|session)|(?:turn|switch) master ?mind(?:ing)?(?: mode)? off|master ?mind(?:ing)?(?: mode)? off|(?:the |our |this )?(?:master ?mind(?:ing)?(?: session)?|session)(?: is|'s) (?:over|done|finished)", "");
pub static MIND_NOTES: Re = Re::new("(?:open|show|show me|read|see|view|pull up|bring up)(?: up)?(?: (?:my|the|our|that))?(?: (?:last|latest|most recent|recent|previous))? master ?mind(?:ing)?(?: session)?(?:'s)?(?: (?:notes|board))?|(?:open|show|show me|read|see|view|pull up|bring up)(?: the| my| our)? (?:notes|board) (?:from|for|of) (?:my|the|our)(?: (?:last|latest|previous))? master ?mind(?:ing)?(?: session)?", "");
pub static BRIEF: Re = Re::new("(?:make|write|copy|create|get|give|generate|prepare)(?: me| us)? (?:(?:the|my|our) (?:master ?mind(?:ing)? )?|(?:a |an )?master ?mind(?:ing)? )(?:brief|handoff|hand off)(?: (?:for|from|of) .{1,40})?", "");
pub static TO_ZEPHYR: Re = Re::new(r"(?P<words>\S.*?)\W+(?:zephyr|zepher|zephir|zefir|sephir|xephyr)\W*", "is");
pub static CALLED: Re = Re::new(r"\W*(?:(?:hey|ok|okay|yo|hi|so|um|uh)\W+)*(?P<name>zephyrs?|zephyr's|zepher|zephir|zefir|zeffer|zeffir|sephir|sephyr|xephyr|zapher|zephyrus|zephr)\b\W*(?P<rest>.*)", "is");
pub static ALERTS: &'static [&'static str] = &["do i have any reminders", "list my reminders", "read my reminders", "show me my reminders", "show my reminders", "what are my alarms", "what are my reminders", "what reminders do i have", "what timers do i have"];
pub static FACTS: &'static [&'static str] = &["list what you remember", "what do you know about how i work", "what do you know about me", "what do you remember", "what do you remember about me", "what have you learned", "what have you learned about me", "what have you picked up about me"];
pub static FROM_NOW: Re = Re::new(r"(?:from now on|from here on(?: out)?|going forward|in (?:the )?future)\b,? (?!(?:turn|switch|set|change|enable|disable|mute|unmute)\b)(?P<what>.+)", "i");
pub static SNOOZE: Re = Re::new("snooze(?: it| that)?(?: for (?P<length>.+))?|(?:10|ten|5|five) more minutes", "");
pub static LEFT: Re = Re::new("how (?:much (?:time|longer)|long)(?: is| do i have)?(?: left)? on (?:my|the) timer|how (?:much time|long)(?: is| do i have)? left(?: on (?:my|the) timer)?", "");
pub static CANCEL: Re = Re::new("(?:cancel|stop|delete|remove|clear|turn off)(?: (?P<all>all(?: of)?))?(?: my| the)? (?P<sort>timer|alarm|reminder)s?(?: (?:about|for|to) (?P<words>.+))?", "");
pub static TELL_ME: Re = Re::new(r"(?:tell|let|notify|alert|warn|ping) me(?: know)? (?:when|once|if|as soon as) (?!you\b|you're\b)(?P<rest>.+)", "");
pub static AGENT_DONE: Re = Re::new(r"(?:(?:the|my|this|that|an|any|one of (?:the|my)|t3 code|t3|claude|codex)\W?s? ?)*(?:agents?|threads?|t3 code|t3|claude|codex)(?: in t3(?: code)?)?(?: is| are|'s)? (?:done|finished|finishes|ready|stops|complete|completes|stopped)(?: working| running)?", "");
pub static TIME_NOW: &'static [&'static str] = &["tell me the time", "what is the time", "what time is it", "what's the time"];
pub static DATE_NOW: &'static [&'static str] = &["what day is it", "what day is it today", "what is the date", "what is today's date", "what's the date", "what's the date today", "what's today's date"];
pub static NOISE: &'static [&'static str] = &["ah", "and", "bye", "cool", "hello", "hey", "hey zephyr", "hi", "hm", "hmm", "i", "just", "mhm", "mm", "nice", "no", "nope", "now", "oh", "ok", "okay", "please", "right", "so", "sure", "thank you", "thanks", "the", "uh", "uh huh", "um", "well", "wow", "yeah", "yep", "yes", "you", "zephyr"];
pub static SITES: &'static [(&'static str, &'static str)] = &[
    ("google", "google.com"),
    ("youtube", "youtube.com"),
    ("gmail", "mail.google.com"),
    ("google maps", "google.com/maps"),
    ("google drive", "drive.google.com"),
    ("google docs", "docs.google.com"),
    ("google calendar", "calendar.google.com"),
    ("google sheets", "sheets.google.com"),
    ("google translate", "translate.google.com"),
    ("reddit", "reddit.com"),
    ("github", "github.com"),
    ("wikipedia", "wikipedia.org"),
    ("netflix", "netflix.com"),
    ("amazon", "amazon.com"),
    ("twitter", "x.com"),
    ("facebook", "facebook.com"),
    ("instagram", "instagram.com"),
    ("linkedin", "linkedin.com"),
    ("twitch", "twitch.tv"),
    ("chatgpt", "chatgpt.com"),
    ("claude", "claude.ai"),
];
pub static SEARCHES: &'static [(&'static str, &'static str)] = &[
    ("google", "google.com/search?q="),
    ("youtube", "youtube.com/results?search_query="),
    ("reddit", "reddit.com/search/?q="),
    ("wikipedia", "wikipedia.org/w/index.php?search="),
    ("github", "github.com/search?q="),
    ("google maps", "google.com/maps/search/"),
    ("google images", "google.com/search?tbm=isch&q="),
    ("twitch", "twitch.tv/search?term="),
];
pub static BROWSERS: &'static str = "(helium|chrome|google chrome|firefox|edge|microsoft edge|brave|opera|vivaldi)";
pub static IN_BROWSER: Re = Re::new("(.+?) (?:in|on|with|using) (?:my )?(helium|chrome|google chrome|firefox|edge|microsoft edge|brave|opera|vivaldi)(?: browser)?", "");
pub static BROWSER_FIRST: Re = Re::new(r"(?:go to|open|use)(?: up)?(?: my)?(?: (?:web ?)?browser)?(?: called)? (helium|chrome|google chrome|firefox|edge|microsoft edge|brave|opera|vivaldi)\b(?: browser)?(?:[^?]{0,90}?)\b(?:and|then)(?: then)? ((?:go to|search|google|look up|open)\b.+)", "");
pub static SITE_NAMES: &'static str = "google images|google maps|wikipedia|youtube|google|reddit|github|twitch";
pub static SEARCH_ON: Re = Re::new("(?:search|look|find)(?: up| for)? (.+?) (?:on|in) (google images|google maps|wikipedia|youtube|google|reddit|github|twitch)", "");
pub static SITE_FIRST: Re = Re::new("(?:(?:go to|open)(?: up)? )?(google images|google maps|wikipedia|youtube|google|reddit|github|twitch) and (?:then )?(?:search|look)(?: up| for)? (.+)|search (google images|google maps|wikipedia|youtube|google|reddit|github|twitch) for (.+)", "");
pub static WEB_SEARCH: Re = Re::new("(?:google|search up|look up|search the web for|search the internet for|search google for) (.+)", "");
pub static VISIT: Re = Re::new("(?:go to|open|open up|visit|take me to|pull up|bring up)(?: the)? (.+?)(?: website| site| page)?", "");
pub static VAGUE: Re = Re::new(r"\b(this|that|these|those|it|its|him|her|them|here|there|screen|selected|highlighted|same|again|above|below|page|tab|window|email|message)\b|\b(?:and|then) (?:then )?(?:open|click|go|send|play|tell|show|find|download|copy|write|type|buy|read|summari[sz]e|give|scroll|press|pick|choose|save|put|add|make|check)\b", "");
pub static LEAVING: Re = Re::new(r"(?:open|launch|start|go to|go on|go into|switch to|pull up|bring up|search|google|look up)\b", "");
pub static WEB: Re = Re::new(r"\b(google|youtube|website|browser|reddit|wikipedia|gmail|[\w-]+\.(?:com|ca|org|net|io|ai|gov|edu))\b", "");
pub static QUICK_BUTTONS: &'static [(&'static str, &'static [&'static str])] = &[
    ("cancel", &["cancel", "cancel autoplay", "cancel auto play", "cancel next video"]),
    ("skip ad", &["skip ad", "skip ads", "skip advertisement"]),
    ("skip intro", &["skip intro"]),
    ("skip recap", &["skip recap"]),
    ("skip", &["skip", "skip ad", "skip ads", "skip intro", "skip recap"]),
    ("dismiss", &["dismiss", "dismiss notification"]),
    ("not now", &["not now", "maybe later"]),
    ("pause", &["pause", "pause video", "pause playback"]),
    ("mute", &["mute", "mute video", "mute audio"]),
    ("close popup", &["close popup", "close pop up", "close notification"]),
];
pub static AGAIN: Re = Re::new("(?:and )?(?:(?:do|press|hit) (?:that|it|this) )?(?:again|once more|one more(?: time)?|another(?: one| time)?)|do the same(?: thing)?(?: again)?|same again|repeat that|keep going", "");
pub static MORE: Re = Re::new("(?:and |just )*(?:(?:a )?(?:little|bit|tiny bit|little bit|touch|smidge)(?: more| further)?|slightly(?: more)?|more|further|not enough)", "");
pub static LESS: Re = Re::new("(?:oh |no |whoa |that's |that was )*(?:(?:a (?:little|bit|tiny bit|little bit) )?(?:too much|too far|less|back)|back (?:a (?:little|bit)|up a (?:little|bit))|not (?:that|so) (?:much|far)|(?:the )?other way)", "");
pub static PRESS: Re = Re::new(r"(?:press|hit|push|tap) (?:the )?(?P<keys>[a-z0-9 +-]+?)(?: keys?)?(?P<times> (?:twice|(?:two|three|four|five|six|seven|eight|nine|ten|\d{1,2}) times))?", "");
pub static KEY_NAMES: &'static [(&'static str, &'static str)] = &[
    ("page up", "pageup"), ("page down", "pagedown"), ("arrow up", "up"), ("arrow down", "down"), ("arrow left", "left"), ("arrow right", "right"),
    ("up arrow", "up"), ("down arrow", "down"), ("left arrow", "left"), ("right arrow", "right"), ("print screen", "printscreen"),
    ("space bar", "space"), ("spacebar", "space"), ("back space", "backspace"), ("windows", "win"), ("command", "ctrl"), ("control", "ctrl"),
    ("return", "enter"), ("escape", "esc"), ("option", "alt"), ("minus", "minus"), ("plus sign", "plus"),
];
pub static TYPE_THIS: Re = Re::new(r"(?:(?:hey |ok |okay )?zephyr,? )?(?:please |can you |just )*(?:type|type out|type in)(?: the words?| exactly)?(?P<mark>[:,]? )(?P<text>\S.*)", "is");
pub static NOT_TYPED: Re = Re::new(r"(?:an?|the|this|that|these|those|my|your|his|her|their|our|some|something|whatever|what|it|in|into|out|up|as|to|for|here|there|again|faster|slower|along|me|him|them|with|about|everything|all|and|on|how|where|when|while)\b", "i");
pub static THEN: Re = Re::new(r"\b(?:and|then) (?:then )?(?:press|hit|send|click|submit|post|search|enter|save|go|open|close|tab)\b", "i");
pub static BESIDE: Re = Re::new("(?P<how>put|place|snap|arrange|show|set|open|tile|have) (?P<one>.+?) (?:and|with) (?P<two>.+?) (?:side by side|next to each other|beside each other)|split (?:the |my )?(?:screen|monitor) (?:between|with) (?P<three>.+?) and (?P<four>.+)", "");
pub static TILE: Re = Re::new("(?:move|drag|put|send|snap|place|throw|shift|dock|stick) (?P<what>.+?)(?: over)?(?: (?:to|on|in|onto|into|at))? (?:the |my )?(?P<spot>(?:left|right|top|bottom) half|(?:top|bottom|upper|lower)[ -](?:left|right)(?:[ -]hand)?(?: corner| quarter)?|(?:left|right)(?:[ -]hand)? side|(?:left|right|middle|center|centre) third|(?:middle|center|centre))(?: of (?:the |my |this )?(?:(?P<named>non[- ]?main|not main|secondary|second|other|side|main|primary|left|right) )?(?P<shown>screen|monitor|display))?", "");
pub static BIGGEST: Re = Re::new("(?:maximi[sz]e|make|blow up) (?P<what>.+?)(?P<full> (?:full size|maximi[sz]ed|as big as possible))?", "");
pub static CENTER: Re = Re::new("cent(?:er|re) (?P<what>this(?: window)?|the window|.+? window)", "");
pub static TALK_BACK: Re = Re::new("(?:start )?(?:read|say|speak)(?:ing)? (?:me )?(?:your |the )?(?:answers|replies|responses)(?: (?:out|aloud|out loud|to me|out to me))?|(?:turn|switch) on (?:your voice|spoken (?:replies|answers)|voice replies)|(?:turn|switch) (?:your voice|spoken (?:replies|answers)) on|talk back(?: to me)?|(?:start talking|talk out loud|speak out loud)(?: to me)?|unmute yourself", "");
pub static NO_TALK_BACK: Re = Re::new("(?:stop|don't|do not|quit) (?:read|say|speak|read out|speak out)(?:ing)? (?:me )?(?:your |the )?(?:answers|replies|responses)(?: (?:out|aloud|out loud|to me))?|(?:turn|switch) off (?:your voice|spoken (?:replies|answers)|voice replies)|(?:turn|switch) (?:your voice|spoken (?:replies|answers)) off|(?:stop|don't|quit) talk(?:ing)?(?: back| out loud)(?: to me)?|mute yourself|(?:answer|reply)(?: me)? (?:silently|in text|without talking)", "");
pub static SPEAKER: Re = Re::new("(?:use|switch to|change (?:your voice )?to|talk (?:in|with)|speak (?:in|with))(?: the)? (?P<name>easton|micah|zoey|juniper|maeve)(?:'s)?(?: voice)?|(?:change|set) your voice to (?P<other>easton|micah|zoey|juniper|maeve)", "");
pub static READ_THIS: Re = Re::new("(?:read|speak|say) (?:me )?(?:this|that|it|the selection|the (?:selected|highlighted) (?:text|part)|what(?: i|'s| is|'ve| i've)? ?(?:selected|highlighted))(?: (?:paragraph|part|text|bit|section|page))?(?: (?:out loud|aloud|out|to me|out loud to me))|read (?:the selection|the (?:selected|highlighted) (?:text|part))", "");
pub static DICTATE: Re = Re::new("(?:start |begin |go into |turn on |switch to |switch on )?(?:dictation(?: mode)?|dictating)(?: on| mode)?|(?:type|write)(?: down)? (?:what|whatever|everything|exactly what) i(?:'m)? say(?:ing)?|take (?:down )?(?:a )?dictation|let me dictate|i(?:'m going to| want to|'ll|'m gonna| wanna) dictate", "");
pub static DICTATED: Re = Re::new("(?:okay |ok |alright |all right )*(?:(?:stop|end|finish|exit|quit|turn off|leave|done|done with|i'm done) (?:the )?(?:dictation(?: mode)?|dictating|typing)|dictation(?: mode)? off|stop typing what i say)", "");
pub static NEW_LINE: Re = Re::new(r"(?i)[,.]?\s*\b(new|next) (line|paragraph)\b[,.]?\s*", "");
pub static SCRATCH: Re = Re::new("(?:no |oops |wait )*(?:scratch that|delete that|erase that|undo that|remove that|take that back)", "");
