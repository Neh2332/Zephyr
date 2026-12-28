import html
import os
import re
import time
from datetime import date, datetime
from pathlib import Path

from PySide6.QtCore import QEvent, QPoint, QRectF, QSize, Qt, QTimer, Signal
from PySide6.QtGui import QColor, QFont, QFontMetrics, QPainter, QPen
from PySide6.QtWidgets import (
    QAbstractButton, QButtonGroup, QGridLayout, QHBoxLayout, QLabel, QLineEdit, QMenu, QPlainTextEdit, QPushButton, QScrollArea, QStackedWidget, QVBoxLayout, QWidget,
)

import alerts
import calls
import desk
import mastermind
import safe
import store
import tongues
import updates
from bar import Press, Wave, accent_fill
from glass import Glass, paint_panel
from motion import Ease
from ui import ACCENT, BRIGHT, FONT, ON_ACCENT, THEMES, bring_forward, icon, menu_style, pointer_icon, soften

PAGES = (("General", "settings"), ("Voice", "mic"), ("Screen", "screen"), ("Calls", "call"), ("Masterminding", "mind"), ("Reminders", "bell"), ("Memory", "memory"), ("History", "history"), ("Usage", "usage"), ("Account", "account"))
SHOWN, MOST_STEPS = 40, 6
SYSTEM_MIC = "Windows default"
SHADOW, RADIUS, GRIP = 28, 22, 6
PLAN = (("five_hour", "Current 5 hours"), ("seven_day", "This week"))


def short(number):
    return f"{number / 1000:.1f}k".replace(".0k", "k") if number >= 1000 else str(int(number))


def when(stamp):
    if not isinstance(stamp, (int, float)) or stamp < time.time():
        return ""
    moment = time.localtime(stamp)
    clock = time.strftime("%I:%M %p", moment).lstrip("0")
    return f"Resets at {clock}" if stamp - time.time() < 86400 else f"Resets {time.strftime('%A', moment)} at {clock}"


def day_of(moment):
    ago = (date.today() - moment.date()).days
    return ("Today", "Yesterday")[ago] if 0 <= ago < 2 else f"{moment:%A, %B} {moment.day}"


class Switch(QAbstractButton):
    def __init__(self, label, on):
        super().__init__(checkable=True, checked=on)
        self.setFixedSize(50, 30)
        self.setAccessibleName(label)
        self.setCursor(Qt.PointingHandCursor)
        self.motion = Ease(self, self.update)
        self.motion.spring("on", 1 if on else 0, 620, 42)
        self.toggled.connect(lambda now: self.motion.aim("on", 1 if now else 0, not self.isVisible()))

    def paintEvent(self, _):
        c, on = self.window().colors, self.motion.value("on")
        brush = QPainter(self)
        brush.setRenderHint(QPainter.Antialiasing)
        if not self.isEnabled():
            brush.setOpacity(0.45)
        track = QRectF(3, 3, 44, 24)
        if self.hasFocus() and self.window().keyboard:
            brush.setPen(QPen(QColor(c["strong"]), 2))
            brush.drawRoundedRect(track.adjusted(-2, -2, 2, 2), 14, 14)
        brush.setPen(Qt.NoPen)
        off = QColor(c["muted"])
        off.setAlphaF(0.4)
        brush.setBrush(off)
        brush.drawRoundedRect(track, 12, 12)
        brush.save()
        brush.setOpacity(brush.opacity() * max(0.0, min(1.0, on)))
        brush.setBrush(accent_fill(track))
        brush.drawRoundedRect(track, 12, 12)
        brush.restore()
        brush.setBrush(QColor(0, 0, 0, 40))
        brush.drawEllipse(QRectF(5 + 20 * on, 6, 20, 20))
        brush.setBrush(QColor("#ffffff"))
        brush.drawEllipse(QRectF(5 + 20 * on, 5, 20, 20))


class Segments(QWidget):
    def __init__(self, names, chosen, picked, label):
        super().__init__()
        self.buttons, self.group = {}, QButtonGroup(self)
        self.motion = Ease(self, self.update)
        self.motion.spring("left", 0, 560, 42)
        self.motion.spring("wide", 0, 560, 42)
        row = QHBoxLayout(self)
        row.setContentsMargins(3, 3, 3, 3)
        row.setSpacing(0)
        font = QFont("Inter")
        font.setPixelSize(13)
        font.setWeight(QFont.DemiBold)
        for name in names:
            button = QPushButton(name)
            button.setObjectName("segment")
            button.setCheckable(True)
            button.setFixedSize(QFontMetrics(font).horizontalAdvance(name) + 26, 28)
            button.setChecked(name == chosen)
            button.setAccessibleName(f"{label}: {name}")
            button.toggled.connect(lambda on, chosen=name: on and (self.slide(), picked(chosen)))
            self.group.addButton(button)
            self.buttons[name] = button
            row.addWidget(button)

    def slide(self, at_once=False):
        now = self.group.checkedButton()
        if now:
            self.motion.aim("left", now.x(), at_once or not self.isVisible())
            self.motion.aim("wide", now.width(), at_once or not self.isVisible())

    def resizeEvent(self, _):
        self.slide(True)

    def showEvent(self, _):
        self.slide(True)

    def paintEvent(self, _):
        c, dark = self.window().colors, self.window().settings["theme"] == "Dark"
        brush = QPainter(self)
        brush.setRenderHint(QPainter.Antialiasing)
        brush.setPen(Qt.NoPen)
        brush.setBrush(QColor(c["raised"]))
        brush.drawRoundedRect(self.rect(), 10, 10)
        thumb = QRectF(self.motion.value("left"), 3, self.motion.value("wide"), self.height() - 6)
        brush.setBrush(QColor(0, 0, 0, 34))
        brush.drawRoundedRect(thumb.translated(0, 1), 8, 8)
        brush.setBrush(QColor("#4dfff0e8" if dark else "#ffffff"))
        brush.drawRoundedRect(thumb, 8, 8)


class Meter(QWidget):
    def __init__(self, label):
        super().__init__()
        self.share = 0.0
        self.setFixedHeight(8)
        self.setAccessibleName(label)

    def fill(self, share):
        self.share = max(0.0, min(1.0, share))
        self.setAccessibleDescription(f"{round(share * 100)}%")
        self.update()

    def paintEvent(self, _):
        c = self.window().colors
        brush = QPainter(self)
        brush.setRenderHint(QPainter.Antialiasing)
        brush.setPen(Qt.NoPen)
        brush.setBrush(QColor(c["press"]))
        brush.drawRoundedRect(self.rect(), 4, 4)
        if self.share:
            body = QRectF(0, 0, max(8, self.width() * self.share), 8)
            brush.setBrush(accent_fill(body))
            brush.drawRoundedRect(body, 4, 4)


class Line(QAbstractButton):
    def __init__(self, text, action):
        super().__init__(text=text)
        self.motion = Ease(self, self.update)
        self.motion.spring("lift", 0, 500, 45)
        self.setAccessibleName(f"Read the notes from {text}")
        self.setCursor(Qt.PointingHandCursor)
        self.setFixedHeight(46)
        self.clicked.connect(lambda: action())

    def enterEvent(self, _):
        self.motion.aim("lift", 1)

    def leaveEvent(self, _):
        self.motion.aim("lift", 0)

    def paintEvent(self, _):
        c, lift = self.window().colors, max(0.0, min(1.0, self.motion.value("lift")))
        brush = QPainter(self)
        brush.setRenderHint(QPainter.Antialiasing)
        brush.setRenderHint(QPainter.SmoothPixmapTransform)
        body = QRectF(self.rect()).adjusted(1, 3, -1, -3)
        fill = QColor(c["press"])
        fill.setAlphaF(fill.alphaF() * (1 if self.isDown() else 0.7 * lift))
        brush.setPen(QPen(QColor(c["strong"]), 2) if self.hasFocus() and self.window().keyboard else Qt.NoPen)
        brush.setBrush(fill)
        brush.drawRoundedRect(body, 10, 10)
        brush.setPen(QColor(c["text"]))
        brush.drawText(self.rect().adjusted(12, 0, -40, 0), Qt.AlignVCenter | Qt.AlignLeft, self.text())
        icon("next", c["text"] if lift > 0.5 else c["second"]).paint(brush, self.width() - 30, (self.height() - 18) // 2, 18, 18)


class SettingsWindow(QWidget):
    changed = Signal(str, object)
    startup = Signal(bool)
    tested, stopped, cleared, signed, called = Signal(), Signal(), Signal(), Signal(str), Signal()
    undone, minded, briefed = Signal(str), Signal(), Signal(str)

    def __init__(self, settings, version, microphones, agent):
        super().__init__(None, Qt.Window | Qt.FramelessWindowHint | Qt.WindowSystemMenuHint | Qt.WindowMinimizeButtonHint | Qt.WindowStaysOnTopHint)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setMouseTracking(True)
        self.glass = Glass(self, SHADOW, RADIUS)
        self.settings, self.version, self.microphones = settings, version, microphones
        self.colors = THEMES[settings["theme"]]
        self.testing, self.tabs, self.groups, self.agent, self.keyboard, self.reading = False, [], {}, agent, False, None
        self.brief_state = (None, "")
        self.setWindowTitle("Zephyr settings")
        self.setWindowIcon(pointer_icon())
        self.setMinimumSize(800, 560)
        self.resize(880, 700)
        row = QHBoxLayout(self)
        row.setContentsMargins(SHADOW + 1, SHADOW + 1, SHADOW + 1, SHADOW + 1)
        row.setSpacing(0)
        row.addWidget(self.build_side())
        self.pages = QStackedWidget()
        for name, _ in PAGES:
            self.pages.addWidget(self.page(name, getattr(self, "build_" + name.lower())))
        self.pages.addWidget(self.build_reader())
        self.pages.currentChanged.connect(lambda _: self.refresh_history())
        right = QVBoxLayout()
        right.setContentsMargins(0, 0, 0, 12)
        right.setSpacing(0)
        right.addLayout(self.build_top())
        right.addWidget(self.pages, 1)
        row.addLayout(right, 1)
        self.restyle()
        self.open_page("General")

    def build_top(self):
        row = QHBoxLayout()
        row.setContentsMargins(0, 10, 10, 0)
        row.setSpacing(4)
        row.addStretch()
        self.frame_buttons = []
        for name, label, action in (("minimize", "Minimize", self.showMinimized), ("close", "Close", self.close)):
            button = QPushButton()
            button.setObjectName("frame")
            button.setAccessibleName(label)
            button.setToolTip(label)
            button.setFixedSize(34, 34)
            button.setIconSize(QSize(16, 16))
            button.setFocusPolicy(Qt.TabFocus)
            button.clicked.connect(action)
            self.frame_buttons.append((button, name))
            row.addWidget(button)
        return row

    def edges(self, spot):
        body, found = self.rect().adjusted(SHADOW, SHADOW, -SHADOW, -SHADOW), Qt.Edges()
        for near, edge in ((spot.x() < body.left() + GRIP, Qt.LeftEdge), (spot.x() > body.right() - GRIP, Qt.RightEdge), (spot.y() < body.top() + GRIP, Qt.TopEdge), (spot.y() > body.bottom() - GRIP, Qt.BottomEdge)):
            if near:
                found |= edge
        return found

    def mouseMoveEvent(self, event):
        edges = self.edges(event.position())
        across, down = bool(edges & (Qt.LeftEdge | Qt.RightEdge)), bool(edges & (Qt.TopEdge | Qt.BottomEdge))
        rising = edges in (Qt.TopEdge | Qt.RightEdge, Qt.BottomEdge | Qt.LeftEdge)
        self.setCursor((Qt.SizeBDiagCursor if rising else Qt.SizeFDiagCursor) if across and down else Qt.SizeHorCursor if across else Qt.SizeVerCursor if down else Qt.ArrowCursor)

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            edges = self.edges(event.position())
            self.windowHandle().startSystemResize(edges) if edges else self.windowHandle().startSystemMove()

    def paintEvent(self, _):
        paint_panel(self, QRectF(self.rect()).adjusted(SHADOW, SHADOW, -SHADOW, -SHADOW), RADIUS, SHADOW)

    def build_side(self):
        side = QWidget()
        side.setObjectName("side")
        side.setAttribute(Qt.WA_StyledBackground)
        side.setFixedWidth(196)
        side.setCursor(Qt.ArrowCursor)
        column = QVBoxLayout(side)
        column.setContentsMargins(12, 20, 12, 16)
        column.setSpacing(4)
        group = QButtonGroup(self)
        for index, (name, _) in enumerate(PAGES):
            button = QPushButton(f"  {name}")
            button.setAccessibleName(name)
            button.setObjectName("tab")
            button.setCheckable(True)
            button.setFixedHeight(38)
            button.setIconSize(QSize(18, 18))
            button.toggled.connect(lambda on, place=index: (self.color_tabs(), on and self.pages.setCurrentIndex(place)))
            button.clicked.connect(lambda _, place=index: self.pages.setCurrentIndex(place))
            group.addButton(button)
            self.tabs.append(button)
            column.addWidget(button)
        column.addStretch()
        version = QLabel(f"Zephyr {self.version}")
        version.setObjectName("help")
        version.setContentsMargins(12, 0, 0, 0)
        column.addWidget(version)
        return side

    def page(self, name, build):
        body = QWidget()
        body.setObjectName("body")
        column = QVBoxLayout(body)
        column.setContentsMargins(28, 0, 28, 16)
        column.setSpacing(0)
        title = QLabel(name)
        title.setObjectName("title")
        column.addWidget(title)
        column.addSpacing(14)
        build(self.card(column))
        column.addStretch()
        body.setCursor(Qt.ArrowCursor)
        area = QScrollArea(widgetResizable=True)
        area.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        area.setFocusPolicy(Qt.NoFocus)
        area.setWidget(body)
        return area

    def card(self, column, title=""):
        if title:
            head = QLabel(title)
            head.setObjectName("head")
            column.addSpacing(20)
            column.addWidget(head)
            column.addSpacing(8)
        box = QWidget()
        box.setObjectName("card")
        box.setAttribute(Qt.WA_StyledBackground)
        inside = QVBoxLayout(box)
        inside.setContentsMargins(18, 4, 18, 4)
        inside.setSpacing(0)
        column.addWidget(box)
        inside.outside = column
        return inside

    def words(self, text):
        label = QLabel(text)
        label.setObjectName("help")
        label.setWordWrap(True)
        return label

    def row(self, column, label, help_text, control):
        if column.count():
            line = QWidget()
            line.setObjectName("line")
            line.setAttribute(Qt.WA_StyledBackground)
            line.setFixedHeight(1)
            column.addWidget(line)
        row = QHBoxLayout()
        row.setContentsMargins(0, 13, 0, 13)
        row.setSpacing(24)
        words = QVBoxLayout()
        words.setSpacing(3)
        words.addWidget(QLabel(label))
        helping = self.words(help_text)
        words.addWidget(helping)
        row.addLayout(words, 1)
        row.addWidget(control, 0, Qt.AlignVCenter)
        column.addLayout(row)
        return helping

    def choices(self, label, key, names):
        box = Segments(names, self.settings[key], lambda chosen: self.changed.emit(key, chosen), label)
        self.groups |= {(key, name): button for name, button in box.buttons.items()}
        return box

    def switch(self, label, key):
        switch = Switch(label, self.settings[key])
        switch.toggled.connect(lambda on: self.changed.emit(key, on))
        return switch

    def button(self, label, action):
        return Press(label, action, words=label, size=34)

    def clear(self, column):
        while column.count():
            item = column.takeAt(0)
            for old in [item.widget()] if item.widget() else [item.layout().itemAt(n).widget() for n in range(item.layout().count())] if item.layout() else []:
                old.hide()
                old.deleteLater()

    def fill(self, column, lines, empty):
        self.clear(column)
        if not lines:
            words = self.words(empty)
            words.setContentsMargins(0, 13, 0, 13)
            column.addWidget(words)
        for place, (text, note, label, action) in enumerate(lines):
            if place:
                line = QWidget()
                line.setObjectName("line")
                line.setAttribute(Qt.WA_StyledBackground)
                line.setFixedHeight(1)
                column.addWidget(line)
            row = QHBoxLayout()
            row.setContentsMargins(0, 8, 0, 8)
            row.setSpacing(12)
            words = QLabel(text)
            words.setWordWrap(True)
            words.setTextFormat(Qt.PlainText)
            row.addWidget(words, 1)
            when_ = QLabel(note)
            when_.setObjectName("second")
            row.addWidget(when_)
            button = Press(f"{label} {text}", action, words=label, size=30) if label != "Remove" else Press(f"Remove {text}", action, "close", size=30)
            row.addWidget(button)
            column.addLayout(row)

    def build_calls(self, column):
        self.call_switch = self.button("Start", self.called.emit)
        self.row(column, "Call mode", "Writes down both sides of a call and gives you the notes when it ends. Your computer's sound is never treated as a command. While it's on, start with \"Zephyr\" to ask for something.", self.call_switch)
        self.row(column, "Where notes go", "Only text is kept, on this PC. The sound itself is never saved. Claude gets the text once, to write the summary.", self.button("Open folder", lambda: (store.CALLS.mkdir(parents=True, exist_ok=True), os.startfile(store.CALLS))))
        self.call_list = self.card(column.outside, "Recent calls")

    def build_reminders(self, column):
        self.row(column, "Sound", "Plays a soft chime with reminders, timers and alerts.", self.switch("Sound", "chime"))
        self.alert_list = self.card(column.outside, "Coming up")
        self.todo_list = self.card(column.outside, "To do")
        self.watch_list = self.card(column.outside, "Watching for you")

    def show_kept(self):
        waiting, memory = self.agent.alerts, self.agent.memory
        self.show_taste()
        spelled = lambda item: f"{alerts.spell_days(item['days'])} at {item['at'].strftime('%I:%M %p').lstrip('0')}" if item["days"] else alerts.spell(item["at"])
        self.fill(self.alert_list, [(item["text"], spelled(item), "Remove", lambda one=item["id"]: waiting.remove(lambda i: i["id"] == one)) for item in list(waiting.items)], "Nothing yet. Say \"remind me at 5 to call Sam\" or \"set a timer for 10 minutes\".")
        self.fill(self.watch_list, [(watch.text or f"{watch.target} is done", watch.title, "Remove", lambda one=watch: self.agent.stop_watch(one)) for watch in list(self.agent.watches)], "Nothing yet. Say \"tell me when the agent is done\".")
        self.fill(self.todo_list, [(item["text"], "", "Done", lambda one=item["text"]: self.tick(one)) for item in desk.todos() if not item.get("done")], "Nothing yet. Say \"add call the bank to my to-do list\".")
        learned = self.agent.mem
        self.fill(self.contact_list, [(f"{c['name']} · {c['app'].title()}", "Conversation ID matched" if c["thread"] else "Name only", "Remove", lambda one=c: learned.remove_contact(one)) for c in learned.contacts], "After a direct send, Zephyr remembers the name, app and conversation ID when available. No message text is saved here.")
        self.fill(self.note_list, [(text, times, "Remove", lambda one=note["id"]: learned.remove(one)) for note, text, times in learned.lines(40)], "Nothing yet. Correct Zephyr, say \"I prefer Spotify for music\" when you ask for something, or \"from now on, open links in Firefox\".")
        self.fill(self.app_list, [(name, use, "Remove", lambda one=name: learned.remove_app(one)) for name, use in learned.usage()], "Nothing yet. Only app names, time and which screen are kept, never what's in them.")
        self.fill(self.fact_list, [(fact, "", "Remove", lambda one=fact: memory.remove(one)) for fact in reversed(list(memory.facts))], "Nothing yet. Say \"remember that my meetings are on Tuesdays\", or type something above.")

    def tick(self, text):
        desk.finish_todo(text)
        self.show_kept()

    def build_masterminding(self, column):
        self.mind_switch = self.button("Start", self.minded.emit)
        self.row(column, "Masterminding", "Think out loud together while Zephyr listens, keeps track of what's decided and what's still open, and learns how you think. It joins in when it helps. Say \"Zephyr\" to ask it something.", self.mind_switch)
        self.row(column, "What gets kept", "Only text is kept, on this PC. The sound itself is never saved. Claude reads the conversation as it goes.", self.button("Open folder", lambda: (store.MINDS.mkdir(parents=True, exist_ok=True), os.startfile(store.MINDS))))
        self.mind_list = self.card(column.outside, "Earlier sessions")
        self.taste_list = self.card(column.outside, "How you think, so far")

    def show_calls(self):
        now = self.agent.call.path if self.agent.call else None
        for column, found, spell, empty in (
            (self.call_list, calls.recent_calls(), calls.spell_start, "Nothing yet. Notes show up here when a call ends."),
            (self.mind_list, mastermind.recent(), lambda path: f"{mastermind.topic(path)}, {calls.spell_start(path)}", "Nothing yet. Each session's board shows up here when it ends."),
        ):
            found = [path for path in found if path != now]
            side = 6 if found else 18
            column.setContentsMargins(side, 4, side, 4)
            if found:
                self.clear(column)
            else:
                self.fill(column, [], empty)
            for path in found:
                column.addWidget(Line(spell(path), lambda one=path: self.open_notes(one)))
        if self.reading and self.pages.currentWidget() is self.reader:
            self.show_notes(self.reading)
        minding = self.agent.minding()
        self.call_switch.change(words="End" if self.agent.call and not minding else "Start")
        self.call_switch.setEnabled(not minding)
        self.mind_switch.change(words="End" if minding else "Start")
        self.mind_switch.setEnabled(minding or not self.agent.call)

    def show_taste(self):
        taste = self.agent.taste
        self.fill(self.taste_list, [(line, "", "Remove", lambda one=line: taste.remove(one)) for line in reversed(list(taste.facts))], "Nothing yet. Zephyr picks up your taste and your reasons as you talk. Remove anything it got wrong.")

    def build_history(self, column):
        self.row(column, "Take things back", "Say \"undo what you just did\", or press Undo below. Messages that were already sent and files that were saved can't be taken back.", self.button("Clear history", lambda: (self.agent.ear.forget(), self.agent.history.clear())))
        self.past_days = QVBoxLayout()
        self.past_days.setContentsMargins(0, 0, 0, 0)
        self.past_days.setSpacing(0)
        column.outside.addLayout(self.past_days)

    def refresh_history(self):
        if self.pages.currentIndex() == [page for page, _ in PAGES].index("History"):
            self.show_history()

    def show_history(self):
        while self.past_days.count():
            old = self.past_days.takeAt(0).widget()
            if old:
                old.hide()
                old.deleteLater()
        past, day, card = self.agent.history, "", None
        if self.agent.ear.skipped:
            card = self.day_card("Skipped, not for Zephyr")
            for line in list(reversed(self.agent.ear.skipped))[:5]:
                self.add_skipped(card, line)
            card = None
        shown = list(reversed(past.items[-SHOWN:]))
        if not shown:
            self.past_days.addSpacing(20)
            card = self.day_card("")
            empty = self.words("Nothing yet. Everything Zephyr does for you is listed here, on this PC only.")
            empty.setContentsMargins(0, 13, 0, 13)
            card.addWidget(empty)
        for item in shown:
            moment = datetime.fromisoformat(item["at"])
            if day_of(moment) != day:
                day = day_of(moment)
                card = self.day_card(day)
            self.add_past(card, item, moment, past.can_undo(item))

    def add_skipped(self, column, line):
        row = QHBoxLayout()
        row.setContentsMargins(0, 9, 0, 9)
        row.setSpacing(16)
        said = QLabel(line["text"])
        said.setTextFormat(Qt.PlainText)
        said.setWordWrap(True)
        row.addWidget(said, 1)
        clock = QLabel(f"{line['at']:%I:%M %p}".lstrip("0"))
        clock.setObjectName("second")
        row.addWidget(clock)
        row.addWidget(Press(f"Do {line['text']}", lambda: self.agent.was_mine(line), words="That was for me", size=30))
        column.addLayout(row)

    def day_card(self, title):
        holder = QWidget()
        column = QVBoxLayout(holder)
        column.setContentsMargins(0, 0, 0, 0)
        column.setSpacing(0)
        self.past_days.addWidget(holder)
        return self.card(column, title)

    def add_past(self, column, item, moment, undo):
        if column.count():
            line = QWidget()
            line.setObjectName("line")
            line.setAttribute(Qt.WA_StyledBackground)
            line.setFixedHeight(1)
            column.addWidget(line)
        row = QHBoxLayout()
        row.setContentsMargins(0, 11, 0, 11)
        row.setSpacing(16)
        words = QVBoxLayout()
        words.setSpacing(3)
        asked = QLabel(item["request"])
        asked.setTextFormat(Qt.PlainText)
        asked.setWordWrap(True)
        words.addWidget(asked)
        steps = item["steps"]
        done = self.words(", ".join([*steps[:MOST_STEPS], *([f"and {len(steps) - MOST_STEPS} more"] if len(steps) > MOST_STEPS else [])]))
        done.setTextFormat(Qt.PlainText)
        words.addWidget(done)
        row.addLayout(words, 1)
        state = {"undone": "Undone", "stopped": "Stopped", "failed": "Didn't work"}.get(item["state"], "")
        clock = QLabel(f"{state}, {moment:%I:%M %p}".replace(", 0", ", ") if state else f"{moment:%I:%M %p}".lstrip("0"))
        clock.setObjectName("second")
        row.addWidget(clock, 0, Qt.AlignTop)
        if undo:
            row.addWidget(Press(f"Undo {item['request']}", lambda: self.undone.emit(item["id"]), words="Undo", size=30), 0, Qt.AlignTop)
        column.addLayout(row)

    def build_reader(self):
        body = QWidget()
        body.setObjectName("body")
        body.setCursor(Qt.ArrowCursor)
        column = QVBoxLayout(body)
        column.setContentsMargins(28, 0, 28, 16)
        column.setSpacing(0)
        top = QHBoxLayout()
        top.setSpacing(8)
        top.addWidget(Press("Back to the list", lambda: self.open_page(self.home_of(self.reading)), "back", size=34))
        self.reader_title = QLabel()
        self.reader_title.setObjectName("title")
        self.reader_title.setWordWrap(True)
        top.addWidget(self.reader_title, 1)
        self.reader_length = QLabel()
        self.reader_length.setObjectName("second")
        top.addWidget(self.reader_length)
        column.addLayout(top)
        self.reader_body = QVBoxLayout()
        self.reader_body.setSpacing(0)
        column.addLayout(self.reader_body)
        column.addStretch()
        self.reader = QScrollArea(widgetResizable=True)
        self.reader.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self.reader.setFocusPolicy(Qt.NoFocus)
        self.reader.setWidget(body)
        return self.reader

    def passage(self, text, rich=True):
        words = QLabel(re.sub(r"\*\*(.+?)\*\*", r"<b>\1</b>", html.escape(text)) if rich else text)
        words.setTextFormat(Qt.RichText)
        words.setWordWrap(True)
        words.setTextInteractionFlags(Qt.TextSelectableByMouse)
        words.setCursor(Qt.IBeamCursor)
        return words

    def home_of(self, path):
        return "Masterminding" if path and path.parent == store.MINDS else "Calls"

    def show_notes(self, path):
        try:
            length, parts, said = calls.read_notes(path)
        except OSError:
            self.reading = None
            self.open_page(self.home_of(path))
            return False
        self.reading = path
        minds, live = path.parent == store.MINDS, bool(self.agent.call) and path == self.agent.call.path
        self.reader_title.setText(mastermind.topic(path) if minds else calls.spell_start(path))
        self.reader_length.setText("Now" if live else f"{calls.spell_start(path)}, {length}" if minds and length else length)
        self.clear(self.reader_body)
        if minds and said:
            self.add_brief(path)
        for name, lines in parts or [("The board", [(False, "Nothing on it yet. Decisions, ideas and open questions show up here as you talk.")]) if live else ("Summary", [(False, "The summary isn't ready, or couldn't be written. What was said is below.")])]:
            card = self.card(self.reader_body, name)
            card.setContentsMargins(18, 14, 18, 14)
            card.setSpacing(8)
            for bullet, text in lines:
                row = QHBoxLayout()
                row.setSpacing(10)
                if bullet:
                    row.addWidget(QLabel("\u2022"), 0, Qt.AlignTop)
                row.addWidget(self.passage(text), 1)
                card.addLayout(row)
        brief = mastermind.brief_of(path).partition(mastermind.WHOLE)[0].removeprefix(mastermind.HANDOVER).strip() if minds else ""
        if brief:
            card = self.card(self.reader_body, "The brief")
            card.setContentsMargins(18, 14, 18, 14)
            words = self.passage(brief, False)
            words.setTextFormat(Qt.MarkdownText)
            card.addWidget(words)
        if said:
            card = self.card(self.reader_body, "What was said")
            card.setContentsMargins(18, 14, 18, 14)
            muted, names = self.colors["muted"], {"Me": "Here" if minds else "You", "Them": "On the call" if minds else "Them"}
            card.addWidget(self.passage("".join(f'<p style="margin:0 0 12px 0"><b>{names.get(who, who)}</b> <span style="color:{muted}">&nbsp;{at}</span><br>{html.escape(text)}</p>' for at, who, text in said), False))
        return True

    def add_brief(self, path):
        self.reader_body.addSpacing(14)
        state = self.brief_state[1] if self.brief_state[0] == path else ""
        button = self.button(state if state in ("Writing", "Copied") else "Copy brief", lambda: self.briefed.emit(str(path)))
        button.rename("Copy a full brief for another AI")
        button.change(main=state != "Writing")
        button.setEnabled(state != "Writing")
        about = {"Writing": "Going through everything you said. This takes a few seconds.", "Copied": "It's on your clipboard. Paste it into your AI."}
        self.row(self.card(self.reader_body), "Brief for a stronger AI", about.get(state, state or "Everything you want and said, in full detail, ready to paste."), button)

    def show_brief(self, path, state):
        self.brief_state = (path, state)
        if self.reading == path and self.pages.currentWidget() is self.reader:
            place = self.reader.verticalScrollBar().value()
            self.show_notes(path)
            QTimer.singleShot(0, lambda: self.reader.verticalScrollBar().setValue(place))

    def open_notes(self, path=None, kind="call"):
        minds = kind == "mastermind"
        if not path and minds and self.agent.minding():
            path = self.agent.call.path
        self.brief_state = self.brief_state if self.brief_state[1] == "Writing" else (None, "")
        path = Path(path) if path else next((one for one in (mastermind.recent() if minds else calls.recent_calls()) if not self.agent.call or one != self.agent.call.path), None)
        self.open(self.home_of(path) if path else "Masterminding" if minds else "Calls")
        if path and self.show_notes(path):
            self.reader.verticalScrollBar().setValue(0)
            self.pages.setCurrentWidget(self.reader)

    def add_fact(self):
        text = self.new_fact.text().strip()
        if text:
            try:
                self.agent.memory.keep(text)
                self.new_fact.clear()
            except ValueError as error:
                self.new_fact.clear()
                self.new_fact.setPlaceholderText(str(error))

    def build_general(self, column):
        self.row(column, "Open Zephyr with", "Shows the bar and puts the cursor in it, ready to type.", self.choices("Open Zephyr with", "shortcut", store.SHORTCUTS))
        self.row(column, "Theme", "Used for the bar, the menu and this window.", self.choices("Theme", "theme", THEMES))
        self.start_switch = Switch("Start with Windows", store.starts_with_windows())
        self.start_switch.setEnabled(bool(store.launch_command()))
        self.start_switch.clicked.connect(self.startup.emit)
        self.row(column, "Start with Windows", "Zephyr waits in the tray after you sign in." if store.launch_command() else "Available in the installed app.", self.start_switch)
        self.row(column, "Instant commands", "Undo, scroll, volume, opening an app by name and similar requests run at once and use no tokens.", self.switch("Instant commands", "instant"))
        self.row(column, "Live context", "Track changes to the active window, selection and focus while you speak. Only relevant hints go to Claude. Off in Careful mode.", self.switch("Live context", "live_context"))
        self.row(column, "Start while I'm talking", "With Live context, click a single matching button like Cancel, Skip Ad or Dismiss as you speak. Without it, reversible steps like opening apps can start early.", self.switch("Start while I'm talking", "flow"))
        self.row(column, "Email and calendar", "Where drafts open. Zephyr fills them in and you send them.", self.choices("Email and calendar", "mail", store.CHOICES["mail"]))
        self.update_button = self.button("Check", self.agent.update)
        self.update_button.setEnabled(updates.installed())
        self.update_words = self.row(column, "Updates", "", self.update_button)
        self.show_update("")
        private = self.card(column.outside, "Privacy")
        self.row(private, "Direct sends", "Skip confirmation for one matching chat message or Instagram Reel you explicitly request. Careful mode always asks.", self.switch("Direct sends", "direct_sends"))
        self.row(private, "Careful mode", "Hides emails, phone, card and ID numbers before a request goes to Claude, sends no pictures, always asks before it sends anything, and turns off commands and app scripts. Names and other words still go to Claude. Slower at visual work.", self.switch("Careful mode", "careful"))
        self.row(private, "Activity log", f"Lists what was asked and what Zephyr did for {safe.KEPT_DAYS} days, on this PC only. Emails and long numbers are left out.", self.switch("Activity log", "log"))
        self.log_words = self.row(private, "Check the log", "Finds lines that were edited or taken out of the middle.", self.button("Check", self.check_log))
        self.row(private, "Save a copy", "Puts the log in your Documents folder as a text file.", self.button("Save", self.save_log))
        self.row(private, "Delete the log", "Removes every line. This can't be undone.", self.button("Delete", self.drop_log))

    def check_log(self):
        lines = safe.read_log()
        self.log_words.setText("Nothing in it yet." if not lines else f"No changes found in {len(lines)} lines." if safe.untouched(lines) else "Something changed this log. Don't rely on it.")

    def save_log(self):
        try:
            self.log_words.setText(f"Saved as {safe.copy_log().name} in Documents." if safe.read_log() else "Nothing in it yet.")
        except OSError:
            self.log_words.setText("The copy couldn't be saved.")

    def drop_log(self):
        safe.LOG.unlink(missing_ok=True)
        self.log_words.setText("The log is empty.")

    def show_update(self, words):
        working = words in ("Checking", "Updating")
        ready = self.agent.newer
        about = "Available in the installed app." if not updates.installed() else "A new version is ready. Zephyr restarts by itself." if ready else "You have the newest version. Zephyr looks for new ones by itself."
        self.update_words.setText({"Checking": "Looking for a new version.", "Updating": "Updating. Zephyr restarts by itself when it's done."}.get(words, words or about))
        self.update_button.rename(words if working else "Update" if ready else "Check")
        self.update_button.change(words=words if working else "Update" if ready else "Check", main=ready)
        self.update_button.setEnabled(updates.installed() and not working)

    def build_voice(self, column):
        self.mic_menu = soften(QMenu(self))
        self.mic_menu.aboutToShow.connect(self.list_mics)
        self.mic_pick = QPushButton()
        self.mic_pick.setObjectName("plain")
        self.mic_pick.setFixedSize(264, 34)
        self.mic_pick.setLayoutDirection(Qt.RightToLeft)
        self.mic_pick.setIconSize(QSize(14, 14))
        self.mic_pick.clicked.connect(lambda: self.mic_menu.popup(self.mic_pick.mapToGlobal(QPoint(0, self.mic_pick.height() + 4))))
        self.row(column, "Microphone", "Windows default follows whatever you plug in.", self.mic_pick)
        self.language_menu = soften(QMenu(self))
        self.language_menu.aboutToShow.connect(self.list_languages)
        self.language_pick = QPushButton()
        self.language_pick.setObjectName("plain")
        self.language_pick.setFixedSize(264, 34)
        self.language_pick.setLayoutDirection(Qt.RightToLeft)
        self.language_pick.setIconSize(QSize(14, 14))
        self.language_pick.clicked.connect(lambda: self.language_menu.popup(self.language_pick.mapToGlobal(QPoint(0, self.language_pick.height() + 4))))
        self.row(column, "Language you speak", "Any language but English needs the Best model, and everything you say while listening is on goes to Claude, so it uses more tokens.", self.language_pick)
        self.show_language()
        self.own_words = QLineEdit(self.settings["words"])
        self.own_words.setObjectName("field")
        self.own_words.setAccessibleName("Words to listen for")
        self.own_words.setPlaceholderText("Names, products, job words")
        self.own_words.setMaxLength(1500)
        self.own_words.setFixedSize(264, 36)
        self.own_words.editingFinished.connect(self.keep_words)
        self.row(column, "Words to listen for", "Names and job words Zephyr should spell right in English, with commas between them. They stay on this PC.", self.own_words)
        self.row(column, "Understanding", "Best hears mumbled and half-said words much better and uses about 1.7 GB of graphics memory. Light frees that up for games.", self.choices("Understanding", "hearing", store.HEARING))
        self.row(column, "Listening key", "Turns listening on and off. While it's on, Zephyr does what you say.", self.choices("Listening key", "talk_key", store.TALK_KEYS))
        self.row(column, "Wait after you stop talking", "Zephyr answers sooner when a sentence sounds finished, and waits longer when you stop halfway.", self.choices("Wait after you stop talking", "silence", store.SILENCE))
        self.row(column, "Skip talk that isn't for me", "Tells requests from ordinary talk on this PC, without tokens. Say \"Zephyr\" first and it always listens. What it skipped is in History until Zephyr closes. It also notes how your voice sounds as a few numbers, never the sound itself, so it can learn your tone later.", self.switch("Skip talk that isn't for me", "only_mine"))
        self.row(column, "Leave out um and uh", "Removes filler words before the request is sent.", self.switch("Leave out um and uh", "tidy_speech"))
        self.test_button = self.button("Test", self.toggle_test)
        self.heard = self.row(column, "Test your microphone", "Say something and see what Zephyr hears. Nothing is sent.", self.test_button)
        self.wave = Wave()
        self.wave.setFixedHeight(40)
        self.wave.hide()
        column.addWidget(self.wave)

    def build_screen(self, column):
        self.row(column, "Pointer speed", "How fast the orange pointer moves. Your own mouse is never moved.", self.choices("Pointer speed", "speed", store.SPEEDS))
        self.row(column, "Pictures of the screen", "When needed is faster and uses fewer tokens. Always sends one with every request.", self.choices("Pictures of the screen", "screenshots", store.SCREENSHOTS))
        self.row(column, "Drawings", "Arrows and notes fade by themselves after 30 seconds.", self.button("Clear drawings", self.cleared.emit))

    def build_memory(self, column):
        self.new_fact = QLineEdit()
        self.new_fact.setObjectName("field")
        self.new_fact.setAccessibleName("Something to remember")
        self.new_fact.setPlaceholderText("Something to remember, such as: my work browser is Firefox")
        self.new_fact.setMaxLength(200)
        self.new_fact.setFixedHeight(36)
        self.new_fact.returnPressed.connect(self.add_fact)
        row = QHBoxLayout()
        row.setContentsMargins(0, 12, 0, 12)
        row.setSpacing(10)
        row.addWidget(self.new_fact, 1)
        row.addWidget(self.button("Add", self.add_fact))
        column.addLayout(row)
        self.fact_list = self.card(column.outside, "What Zephyr remembers")
        learning = self.card(column.outside, "Zephyr-Mem")
        self.row(learning, "Learn how I like things", "Notes what you correct, prefer and undo, what worked, and which apps you use. Notes stay on this PC. Only your rules and the notes that fit a request go to Claude with it. Taking notes uses no tokens.", self.switch("Learn how I like things", "learn"))
        self.row(learning, "Start over", "Forgets learned notes, contacts and app usage.", self.button("Forget all", self.agent.mem.clear))
        self.contact_list = self.card(column.outside, "People you message")
        self.note_list = self.card(column.outside, "What it picked up")
        self.app_list = self.card(column.outside, "How you use your PC")
        rules = self.card(column.outside, "How Zephyr should behave")
        self.notes = QPlainTextEdit(self.settings["instructions"])
        self.notes.setAccessibleName("How Zephyr should behave")
        self.notes.setPlaceholderText("Example: open links in Firefox. Ask before closing anything.")
        self.notes.setFixedHeight(120)
        self.notes.setTabChangesFocus(True)
        self.notes.installEventFilter(self)
        self.count = QLabel()
        self.count.setObjectName("help")
        self.notes.textChanged.connect(self.count_notes)
        self.count_notes()
        rules.setContentsMargins(18, 16, 18, 14)
        rules.setSpacing(8)
        for item in (self.words("Followed on every request, so shorter is better."), self.notes, self.count):
            rules.addWidget(item)

    def build_usage(self, column):
        self.meters, planned = {}, self.settings["claude"] == "plan"
        column.setContentsMargins(18, 4, 18, 16)
        for key, label in PLAN if planned else ():
            top = QHBoxLayout()
            top.addWidget(QLabel(label), 1)
            amount = QLabel("Not known yet")
            amount.setObjectName("second")
            top.addWidget(amount)
            meter, reset = Meter(label), QLabel("Shows after your next request")
            reset.setObjectName("help")
            column.addSpacing(16)
            column.addLayout(top)
            column.addSpacing(8)
            column.addWidget(meter)
            column.addSpacing(8)
            column.addWidget(reset)
            self.meters[key] = (meter, amount, reset)
        if planned:
            column = self.card(column.outside, "What Zephyr used")
        column.setContentsMargins(18, 14, 18, 16)
        self.table = QGridLayout()
        self.table.setHorizontalSpacing(24)
        self.table.setVerticalSpacing(12)
        self.table.setColumnStretch(0, 1)
        self.cells = {}
        for place, name in enumerate(("Today", "Last 7 days"), 1):
            head = QLabel(name)
            head.setObjectName("second")
            self.table.addWidget(head, 0, place, Qt.AlignRight)
        for line, name in enumerate(("Requests", "New tokens read", "Reused tokens", "Tokens written", "Average time"), 1):
            self.table.addWidget(QLabel(name), line, 0)
            for place in (1, 2):
                cell = self.cells[line, place] = QLabel("0")
                self.table.addWidget(cell, line, place, Qt.AlignRight)
        column.addLayout(self.table)
        column.addSpacing(16)
        words = QLabel("It stops before paid credits would be used. Reused tokens count for about a tenth." if self.settings["claude"] == "plan" else "Anthropic bills your API key for these. Set a spending limit in the Claude Console. Reused tokens cost about a tenth.")
        words.setObjectName("help")
        words.setWordWrap(True)
        column.addWidget(words)

    def build_account(self, column):
        self.sign_button = self.button("Remove key", lambda: self.signed.emit(""))
        self.account = self.row(column, "Claude", "Connecting to Claude", self.sign_button)
        self.sign_button.hide()
        if self.settings["claude"] == "plan":
            column.addWidget(self.words("Zephyr works with your Claude subscription, through the Claude Code sign-in on this PC. To change accounts, sign in again in Claude Code."))
            column.addSpacing(12)
            return
        self.key_field = QLineEdit()
        self.key_field.setObjectName("field")
        self.key_field.setAccessibleName("Claude API key")
        self.key_field.setPlaceholderText("Paste your Claude API key")
        self.key_field.setEchoMode(QLineEdit.Password)
        self.key_field.setMaxLength(300)
        self.key_field.setFixedHeight(36)
        self.key_field.returnPressed.connect(self.keep_key)
        row = QHBoxLayout()
        row.setContentsMargins(0, 12, 0, 6)
        row.setSpacing(10)
        row.addWidget(self.key_field, 1)
        row.addWidget(self.button("Save", self.keep_key))
        column.addLayout(row)
        column.addWidget(self.words("Make a key in the Claude Console, under API keys. Anthropic bills you for what Zephyr uses, so set a spending limit there. The key is kept in Windows Credential Manager and only goes to Anthropic."))
        column.addSpacing(12)

    def keep_key(self):
        key = self.key_field.text().strip()
        if not key.startswith("sk-ant-"):
            self.account.setText("That isn't a Claude API key. They start with sk-ant-")
            return
        self.key_field.clear()
        self.signed.emit(key)

    def open_page(self, name):
        place = [page for page, _ in PAGES].index(name)
        self.tabs[place].setChecked(True)
        self.pages.setCurrentIndex(place)

    def open(self, page=None):
        if page:
            self.open_page(page)
        self.show_stats()
        self.show_kept()
        self.show_calls()
        self.refresh_history()
        self.setWindowState(self.windowState() & ~Qt.WindowMinimized)
        self.show()
        self.raise_()
        self.activateWindow()
        bring_forward(int(self.winId()))
        self.setFocus()

    def reflect(self, key, value):
        button = self.groups.get((key, value))
        if button and not button.isChecked():
            button.setChecked(True)
        if key == "theme":
            self.restyle()
        if key == "microphone":
            self.show_mic()
        if key == "language":
            self.show_language()

    def list_languages(self):
        self.language_menu.clear()
        for name in tongues.NAMES:
            action = self.language_menu.addAction(name, lambda chosen=name: self.changed.emit("language", chosen))
            if name == self.settings["language"]:
                action.setIcon(icon("check", self.colors["strong"]))

    def show_language(self):
        self.language_pick.setText(self.settings["language"])
        self.language_pick.setAccessibleName(f"Language you speak: {self.settings['language']}")

    def list_mics(self):
        self.mic_menu.clear()
        for name in (SYSTEM_MIC, *self.microphones()):
            value = "" if name == SYSTEM_MIC else name
            action = self.mic_menu.addAction(name, lambda chosen=value: self.changed.emit("microphone", chosen))
            if value == self.settings["microphone"]:
                action.setIcon(icon("check", self.colors["strong"]))

    def show_mic(self):
        name = self.settings["microphone"] or SYSTEM_MIC
        self.mic_pick.setText(self.mic_pick.fontMetrics().elidedText(name, Qt.ElideRight, 208))
        self.mic_pick.setToolTip(name)
        self.mic_pick.setAccessibleName(f"Microphone: {name}")

    def toggle_test(self):
        (self.stopped if self.testing else self.tested).emit()

    def show_test(self, testing, words):
        self.testing = testing
        self.test_button.change(words="Stop" if testing else "Test")
        self.wave.clear()
        self.wave.setVisible(testing)
        self.heard.setText(words)

    def count_notes(self):
        self.count.setText(f"{len(self.notes.toPlainText().strip())} of 2000 characters")

    def keep_words(self):
        self.changed.emit("words", self.own_words.text().strip())

    def keep_notes(self):
        text = self.notes.toPlainText().strip()[:2000]
        if text != self.settings["instructions"]:
            self.changed.emit("instructions", text)

    def show_plan(self, info):
        windows = info.get("unifiedWindows") or {}
        for key, (meter, amount, reset) in self.meters.items():
            if key in windows:
                used = windows[key].get("utilization") or 0
                meter.fill(used)
                amount.setText(f"{round(used * 100)}% used")
                reset.setText(when(windows[key].get("resetsAt") or windows[key].get("resets_at")))

    def show_stats(self):
        for place, days in ((1, 0), (2, 6)):
            total = store.usage_since(days)
            tasks = total.get("tasks", 0)
            values = (short(tasks), short(total.get("input", 0)), short(total.get("cached", 0)), short(total.get("output", 0)), f"{total.get('seconds', 0) / tasks:.1f} s" if tasks else "None yet")
            for line, value in enumerate(values, 1):
                self.cells[line, place].setText(value)

    def show_account(self, text, signed_in):
        self.account.setText(text)
        self.sign_button.setVisible(signed_in and self.settings["claude"] == "key")

    def restyle(self):
        c = self.colors = THEMES[self.settings["theme"]]
        self.setStyleSheet(f"""
            QWidget {{ {FONT}; font-size: 14px; color: {c['text']}; }}
            QScrollArea, QWidget#body {{ background: transparent; border: 0; }}
            QWidget#side {{ background: {c['raised']}; border-right: 1px solid {c['line']}; border-top-left-radius: 21px; border-bottom-left-radius: 21px; }}
            QWidget#line {{ background: {c['line']}; }}
            QWidget#card {{ background: {c['raised']}; border: 1px solid {c['line']}; border-radius: 16px; }}
            QLabel {{ background: transparent; }}
            QLabel#title {{ font-size: 24px; font-weight: 600; }}
            QLabel#head {{ font-size: 13px; font-weight: 600; color: {c['second']}; padding-left: 4px; }}
            QLabel#help {{ font-size: 13px; color: {c['muted']}; }}
            QLabel#second {{ font-size: 13px; color: {c['muted']}; }}
            QPushButton {{ border: 2px solid transparent; border-radius: 10px; background: transparent; }}
            QPushButton#tab {{ text-align: left; padding: 0 10px; font-weight: 500; color: {c['second']}; }}
            QPushButton#tab:hover {{ background: {c['raised']}; }}
            QPushButton#tab:checked {{ background: qlineargradient(x1:0, y1:0, x2:1, y2:1, stop:0 {BRIGHT}, stop:1 {ACCENT}); color: {ON_ACCENT}; font-weight: 600; }}
            QPushButton#frame:hover {{ background: {c['press']}; }}
            QPushButton#segment {{ font-size: 13px; padding: 0; color: {c['second']}; border-radius: 8px; }}
            QPushButton#segment:checked {{ color: {c['text']}; font-weight: 600; }}
            QPushButton#plain {{ background: {c['raised']}; border: 1px solid {c['line']}; border-radius: 17px; padding: 0 14px; }}
            QPushButton#plain:hover {{ background: {c['press']}; }}
            QPushButton:focus {{ border-color: {c['strong']}; }}
            QPlainTextEdit, QLineEdit#field {{ background: {c['raised']}; border: 1px solid {c['line']}; border-radius: 12px; padding: 6px 8px; placeholder-text-color: {c['muted']}; selection-background-color: {ACCENT}; selection-color: {ON_ACCENT}; }}
            QPlainTextEdit:focus, QLineEdit#field:focus {{ border-color: {ACCENT}; }}
            QScrollBar:vertical {{ background: transparent; width: 10px; margin: 2px; }}
            QScrollBar::handle:vertical {{ background: {c['press']}; border-radius: 3px; min-height: 32px; }}
            QScrollBar::add-line, QScrollBar::sub-line, QScrollBar::add-page, QScrollBar::sub-page {{ background: transparent; height: 0; }}
            QToolTip {{ background: {c['base']}; color: {c['text']}; border: 1px solid {c['line']}; padding: 4px; }}
        """)
        self.mic_menu.setStyleSheet(menu_style(c))
        if self.reading:
            self.show_notes(self.reading)
        self.color_tabs()
        self.mic_pick.setIcon(icon("down", c["second"]))
        self.language_pick.setIcon(icon("down", c["second"]))
        self.show_mic()
        for button, name in self.frame_buttons:
            button.setIcon(icon(name, c["second"]))
        self.update()

    def color_tabs(self):
        for button, (_, name) in zip(self.tabs, PAGES):
            button.setIcon(icon(name, ON_ACCENT if button.isChecked() else self.colors["second"]))

    def eventFilter(self, target, event):
        if target is self.notes and event.type() == QEvent.FocusOut:
            self.keep_notes()
        return super().eventFilter(target, event)

    def focusNextPrevChild(self, forward):
        self.keyboard = True
        return super().focusNextPrevChild(forward)

    def keyPressEvent(self, event):
        if event.key() == Qt.Key_Escape:
            self.close()
        else:
            super().keyPressEvent(event)

    def closeEvent(self, event):
        self.keep_notes()
        self.keep_words()
        if self.testing:
            self.stopped.emit()
        super().closeEvent(event)
