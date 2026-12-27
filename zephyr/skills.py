import re

MOUSE = re.compile(r"\b(?:drag|curved?|lasso|trace|slowly|hold(?:ing)? (?:down )?(?:shift|ctrl|control|alt)|(?:ctrl|control|shift|alt) ?(?:and |\+ ?)?(?:drag|scroll|click)|zoom (?:in|out)|sideways|horizontally|right.?drag|slider|knob|resize|rotate|sketch|sign(?:ature)?)\b", re.I)
MOVES = "drag takes more points for a curve (drag 10,20 40,60 90,20) and slow, right, ctrl, shift or alt at the end. scroll 5 shift goes sideways, scroll -5 ctrl zooms in."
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
    "chat": (r"(?:slack|discord)\.exe", "ctrl+k jumps to a person or channel by name."),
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
    name = next((name for name, (where, _) in APPS.items() if re.search(where, line, re.I)), None)
    if name and name not in told:
        told.add(name)
        found.append(f"Keys here: {APPS[name][1]}")
    return " ".join(found)
