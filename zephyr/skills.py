import re

MOUSE = re.compile(r"\b(?:drag|curved?|lasso|trace|slowly|hold(?:ing)? (?:down )?(?:shift|ctrl|control|alt)|(?:ctrl|control|shift|alt) ?(?:and |\+ ?)?(?:drag|scroll|click)|zoom (?:in|out)|sideways|horizontally|right.?drag|slider|knob|resize|rotate|sketch|sign(?:ature)?)\b", re.I)
MOVES = "drag takes more points for a curve (drag 10,20 40,60 90,20) and slow, right, ctrl, shift or alt at the end. scroll 5 shift goes sideways, scroll -5 ctrl zooms in."
REACT = re.compile(r"\b(?:human ?benchmark|react(?:ion|s)?|reflex(?:es)?|quick.?time|(?:as soon as|the (?:moment|second|instant)|when(?:ever)?) (?:it|that|this|the \w+|something|one|a \w+) (?:\w+ )?(?:turns?|changes?|goes|appears?|pops?|lights?|flashes))\b", re.I)
SIGNAL = "Never look and then click for fast things, use react. Put the click that starts it and react in one call, with every round in its number. It also gets past the screens between rounds."
RECALL = re.compile(r"\b(?:human ?benchmark|verbal memory|memory (?:test|game)|(?:seen|came up|shown|showed|appeared) (?:it |them |already |before|earlier)|seen (?:or|and) new|new or seen|repeated words?)", re.I)
FLASH = re.compile(r"\b(?:human ?benchmark|(?:number|visual|chimp|digit|memory) (?:memory|span|test|game)|(?:numbers?|letters?|tiles?|them) in (?:the right |alphabetical )?order|ascending|(?:lowest|smallest|low|small) to|disappears?|vanish(?:es)?|goes away|flash(?:es|ed|ing)?)\b", re.I)
ROUNDS = "These do every round without looking back: repeat (types back what showed and went away), order (clicks numbers or letters from the lowest up, even once hidden), echo N (tiles that light up, one by one or together). Put the click that starts it in the same call."
MEMORY = "Never go by memory for what came up earlier. recall N A B does every round itself: for each text shown at N it clicks A if it came up before, else B. Use X,Y for N if it's a picture. Elsewhere, (shown before) marks what did."
PUZZLE = re.compile(r"\b(?:puzzles?|riddles?|solve|sudoku|crosswords?|word ?search|sliding tiles?|15 puzzle|tic.?tac.?toe|noughts and crosses|maze|labyrinth|(?:perfect|a|an|draw) (?:circle|oval)|neal\.? ?fun|password game|not a robot|(?:draw|trace|copy)\b.*\b(?:from memory|by hand|constellation|logo|island|shape)|(?:keep|spam|mash) ?(?:click|press|tapp?)?ing|clicker|as many times)\b", re.I)
WAYS = "Read every rule and take a shot first. Work out the whole answer, put all its steps in one call, then look and go on to the next level. trace circle X,Y RADIUS; oval X,Y WIDE TALL; line X,Y X,Y X,Y draws exact shapes by hand on any canvas. mash N 50 or mash key space 50 presses many times. maze X,Y X,Y drags from start to end between the walls. Never count or search by eye, use solve: count TEXT (length, digit sum, Roman numerals, elements), sudoku ROW/ROW (0 is blank), words ROW/ROW | WORD WORD (word search), slide ROW/ROW (0 is the gap, spaces between numbers), crosses XO./.X./... | o (the best move for o)."
APPS = {
    "excel": (r"excel\.exe", "ctrl+g goes to a typed cell, tab and enter move on, f2 edits, alt+plus sums, ctrl+shift+l filters."),
    "word": (r"winword\.exe", "ctrl+h replaces, ctrl+alt+1 makes a heading, ctrl+shift+l a list, f12 saves as."),
    "powerpoint": (r"powerpnt\.exe", "ctrl+m adds a slide, ctrl+d copies the selected thing, f5 presents."),
    "photoshop": (r"photoshop\.exe", "v moves, b brush, e eraser, t text, w selects, ctrl+t resizes, ctrl+j copies the layer, ctrl+d deselects."),
    "illustrator": (r"illustrator\.exe", "v selects, p pen, t text, m rectangle, l ellipse, ctrl+g groups."),
    "premiere": (r"adobe premiere pro\.exe", "space plays, ctrl+k cuts at the playhead, shift+delete closes the gap, ctrl+m exports."),
    "after effects": (r"afterfx\.exe", "space previews, p position, s scale, r rotation, t opacity, ctrl+m adds to the render queue."),
    "resolve": (r"resolve\.exe", "space plays, ctrl+b cuts at the playhead, delete closes the gap, ctrl+t adds a transition."),
    "capcut": (r"capcut\.exe", "space plays, ctrl+b cuts at the playhead, delete removes the clip, ctrl+e exports."),
    "autocad": (r"acad\.exe", "type a command such as LINE, CIRCLE or TRIM and press enter, then type points as x,y. esc cancels, Z enter E enter shows everything."),
    "revit": (r"revit\.exe", "type two letters to start a tool: wa wall, dr door, wn window, dl line, mv move. esc twice ends it."),
    "blender": (r"blender\.exe", "g moves, r turns, s scales, then x, y or z, a number and enter. shift+a adds, tab edits, f12 renders."),
    "figma": (r"figma\.exe|\bfigma\b", "f frame, r rectangle, o ellipse, t text, ctrl+d copies, shift+a adds auto layout."),
    "vs code": (r"(?:code|cursor|windsurf)\.exe", "ctrl+p opens a file by name, ctrl+shift+p runs a command, ctrl+shift+f searches everything."),
    "discord": (r"discord\.exe", "For DMs click a profile or Find or start a conversation and type @name. Click the user result. # is a channel and * is a server."),
    "chat": (r"slack\.exe", "ctrl+k jumps to a person or channel by name."),
    "outlook": (r"(?:outlook|olk)\.exe", "ctrl+n writes, ctrl+r replies, ctrl+shift+r replies to all, ctrl+e searches."),
    "gmail": (r"\bgmail\b", "open https://mail.google.com/mail/u/0/#search/WORDS searches the mail."),
    "ableton": (r"ableton live.*\.exe", "space plays, tab swaps the two views, ctrl+t adds an audio track, ctrl+shift+t a midi track, ctrl+e splits."),
    "fl studio": (r"fl(?:64)?\.exe", "space plays, f5 playlist, f6 steps, f7 piano roll, f9 mixer."),
    "audacity": (r"audacity\.exe", "space plays, ctrl+i splits, ctrl+a selects all, ctrl+shift+e exports."),
}


def tip(request, headline, told):
    found = []
    if "mouse" not in told and MOUSE.search(request):
        told.add("mouse")
        found.append(MOVES)
    line = headline.split("\n")[0]
    if "react" not in told and REACT.search(f"{request} {line}"):
        told.add("react")
        found.append(SIGNAL)
    if "recall" not in told and RECALL.search(f"{request} {line}"):
        told.add("recall")
        found.append(MEMORY)
    if "flash" not in told and FLASH.search(f"{request} {line}"):
        told.add("flash")
        found.append(ROUNDS)
    if "puzzle" not in told and PUZZLE.search(f"{request} {line}"):
        told.add("puzzle")
        found.append(WAYS)
    name = next((name for name, (where, _) in APPS.items() if re.search(where, line, re.I)), None)
    if name and name not in told:
        told.add(name)
        found.append(f"Keys here: {APPS[name][1]}")
    return " ".join(found)
