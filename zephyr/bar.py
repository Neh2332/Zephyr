import math
import time
from collections import deque

import win32gui
from PySide6.QtCore import QEvent, QPoint, QPointF, QRect, QRectF, QSize, Qt, QTimer, Signal
from PySide6.QtGui import QColor, QCursor, QFont, QFontMetrics, QLinearGradient, QPainter, QPen, QPixmap
from PySide6.QtWidgets import QAbstractButton, QApplication, QHBoxLayout, QLabel, QLineEdit, QPlainTextEdit, QStackedWidget, QVBoxLayout, QWidget

from flight import Flight
from glass import Glass, paint_glass, paint_panel
from monitors import inside_of, monitor_of, monitors, pick, spot_in
from motion import Ease, lively
from store import save_settings
from ui import ACCENT, BRIGHT, FLOATING, FONT, ON_ACCENT, THEMES, bring_forward, icon

WIDTH, SHADOW, RADIUS, TALL, DOWN = 540, 28, 26, 52, 12
LINGER = 2.5
INSIDE = WIDTH - 44
SMALL, LONG = 58, 220


def accent_fill(rect, lift=0.0):
    fill = QLinearGradient(rect.topLeft(), rect.bottomRight())
    fill.setColorAt(0, QColor(BRIGHT).lighter(100 + round(8 * lift)))
    fill.setColorAt(1, QColor(ACCENT).lighter(100 + round(10 * lift)))
    return fill


class Press(QAbstractButton):
    def __init__(self, label, action, picture="", words="", main=False, size=36):
        super().__init__()
        self.picture, self.words, self.main, self.on = picture, words, main, False
        self.motion = Ease(self, self.update)
        self.motion.spring("lift", 0, 500, 45)
        self.motion.spring("push", 0, 900, 38)
        self.rename(label)
        self.setFocusPolicy(Qt.TabFocus)
        self.setCursor(Qt.PointingHandCursor)
        self.setFixedHeight(size)
        if words:
            self.face = QFont("Inter")
            self.face.setPixelSize(13)
            self.face.setWeight(QFont.DemiBold)
            self.setMinimumWidth(self.needed())
        else:
            self.setFixedWidth(size)
        self.clicked.connect(lambda: action())
        self.pressed.connect(lambda: self.motion.aim("push", 1))
        self.released.connect(lambda: self.motion.aim("push", 0))

    def rename(self, label):
        self.setAccessibleName(label)
        self.setToolTip("" if self.words else label)

    def change(self, **changes):
        for name, value in changes.items():
            setattr(self, name, value)
        if changes.get("words"):
            self.setMinimumWidth(self.needed())
        self.update()

    def needed(self):
        return min(INSIDE, QFontMetrics(self.face).horizontalAdvance(self.words) + 32)

    def enterEvent(self, _):
        self.motion.aim("lift", 1)

    def leaveEvent(self, _):
        self.motion.aim("lift", 0)

    def paintEvent(self, _):
        c, lift = self.window().colors, max(0.0, min(1.0, self.motion.value("lift")))
        brush = QPainter(self)
        brush.setRenderHint(QPainter.Antialiasing)
        brush.setRenderHint(QPainter.SmoothPixmapTransform)
        middle, shrink = QRectF(self.rect()).center(), 1 - 0.08 * self.motion.value("push")
        brush.translate(middle)
        brush.scale(shrink, shrink)
        brush.translate(-middle)
        body = QRectF(self.rect()).adjusted(1, 1, -1, -1)
        lit = (self.main or self.on) and self.isEnabled()
        brush.setPen(Qt.NoPen)
        if lit:
            brush.setBrush(accent_fill(body, lift))
        else:
            fill = QColor(c["press"])
            fill.setAlphaF(fill.alphaF() * (0.55 + 0.45 * lift if self.words else lift))
            brush.setBrush(fill)
        brush.drawRoundedRect(body, body.height() / 2, body.height() / 2)
        if self.hasFocus() and self.window().isActiveWindow():
            brush.setBrush(Qt.NoBrush)
            brush.setPen(QPen(QColor(c["strong"]), 2))
            brush.drawRoundedRect(body, body.height() / 2, body.height() / 2)
        ink = ON_ACCENT if lit else c["text"] if self.words or lift > 0.5 else c["second"]
        if self.words:
            brush.setFont(self.face)
            brush.setPen(QColor(ink))
            brush.drawText(self.rect(), Qt.AlignCenter, QFontMetrics(self.face).elidedText(self.words, Qt.ElideRight, self.width() - 28))
        else:
            side = round(self.height() / 2)
            icon(self.picture, ink if self.isEnabled() else c["faint"]).paint(brush, (self.width() - side) // 2, (self.height() - side) // 2, side, side)


class Wave(QWidget):
    def __init__(self, bars=44, thick=3.0, name="Listening"):
        super().__init__()
        self.levels, self.thick = deque([0.0] * bars, bars), thick
        self.setAccessibleName(name)

    def feed(self, level):
        loud = min(1.0, math.sqrt(level) * 2.6)
        quiet = loud < 0.09
        still = quiet and not any(self.levels)
        self.levels.append(0.0 if quiet else loud)
        if not still:
            self.update()

    def clear(self):
        self.levels.extend([0.0] * len(self.levels))
        self.update()

    def paintEvent(self, _):
        brush = QPainter(self)
        brush.setRenderHint(QPainter.Antialiasing)
        brush.setPen(Qt.NoPen)
        step, middle = self.width() / len(self.levels), self.height() / 2
        for place, level in enumerate(self.levels):
            near = place / len(self.levels)
            color = QColor(BRIGHT if level else ACCENT)
            color.setAlphaF(0.35 + 0.65 * near if level else 0.3 + 0.25 * near)
            brush.setBrush(color)
            tall = self.thick + level * (self.height() - self.thick - 2)
            brush.drawRoundedRect(QRectF(place * step + (step - self.thick) / 2, middle - tall / 2, self.thick, tall), self.thick / 2, self.thick / 2)


class Bar(QWidget):
    asked, answered, snoozed, noted, briefed = Signal(str), Signal(str), Signal(str), Signal(str), Signal(str)
    mic, stop, opened, call, mind, power, put_down = Signal(), Signal(), Signal(), Signal(), Signal(), Signal(), Signal(bool)

    def __init__(self, settings):
        super().__init__(None, FLOATING)
        self.settings, self.colors = settings, THEMES[settings["theme"]]
        self.hearing, self.dragging, self.from_spot = False, False, QPoint()
        self.grip, self.held = QPoint(), None
        self.carried, self.rest_at = False, None
        self.state, self.questioning, self.previous, self.compact, self.talking = "starting", False, 0, False, False
        self.tucked, self.away, self.flight, self.perch = False, False, None, QRect
        self.on_call, self.alarms, self.energy, self.painted_energy, self.fresh, self.keep_until, self.read_by = None, [], 0.0, 0.0, 0.0, 0.0, 0.0
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.setWindowTitle("Zephyr")
        self.motion = Ease(self, self.reshape)
        self.motion.spring("wide", WIDTH)
        self.motion.spring("tall", TALL)
        self.glass = Glass(self, SHADOW, RADIUS, self.shape)
        self.body = QWidget(self)
        self.inner = QWidget(self.body)
        self.column = QVBoxLayout(self.inner)
        self.column.setContentsMargins(0, 0, 0, 0)
        self.column.setSpacing(0)
        self.column.setSizeConstraint(QVBoxLayout.SetNoConstraint)
        for part in (self.build_controls(), self.build_call(), self.build_alarm(), self.build_reply(), self.build_note()):
            self.column.addWidget(part)
        self.note_timer = QTimer(self, singleShot=True, interval=12000, timeout=lambda: (self.note.hide(), self.settle()))
        self.reply_timer = QTimer(self, singleShot=True, interval=9000, timeout=self.fold)
        self.clock = QTimer(self, interval=1000, timeout=self.tell_time)
        self.shrinking = QTimer(self, singleShot=True, timeout=self.shrink)
        self.shine = QTimer(self, interval=33, timerType=Qt.PreciseTimer, timeout=self.update)
        self.restyle()
        self.set_state("starting", "Starting")

    def label(self, name, wide=INSIDE):
        label = QLabel()
        label.setObjectName(name)
        label.setTextFormat(Qt.PlainText)
        label.setWordWrap(bool(wide))
        if wide:
            label.setFixedWidth(wide)
        return label

    def fill_label(self, label, text):
        label.setText(text)
        label.setVisible(bool(text))
        label.setFixedHeight(label.heightForWidth(label.width()) if text else 0)

    def build_controls(self):
        self.controls = QWidget()
        self.controls.setFixedHeight(TALL)
        row = QHBoxLayout(self.controls)
        row.setContentsMargins(8, 0, 8, 0)
        row.setSpacing(4)
        self.mic_button = Press("Turn listening on", self.mic.emit, "mic")
        self.composer = QLineEdit()
        self.composer.setAccessibleName("Task")
        self.composer.setMaxLength(4000)
        self.composer.returnPressed.connect(self.send)
        self.composer.textChanged.connect(lambda: self.refresh_buttons())
        self.composer.installEventFilter(self)
        self.wave = Wave()
        self.status = self.label("status", 0)
        self.middle = QStackedWidget()
        for page in (self.composer, self.wave, self.status):
            self.middle.addWidget(page)
        self.middle.setFixedHeight(36)
        self.small = Wave(11, 3.0, "Listening")
        self.small.setFixedSize(SMALL, 24)
        self.long = Wave(40, 3.0, "Hearing you")
        self.long.setFixedSize(LONG, 30)
        self.send_button = Press("Send", self.send, "send", main=True)
        self.stop_button = Press("Stop (Esc twice)", self.stop.emit, "stop")
        self.call_button = Press("Start call mode", self.call.emit, "call")
        self.mind_button = Press("Start masterminding", self.mind.emit, "mind")
        self.settings_button = Press("Settings", self.opened.emit, "settings")
        self.close_button = Press("Hide Zephyr", self.tuck, "close")
        self.power_button = Press("Quit Zephyr", self.power.emit, "power")
        for item in (self.mic_button, self.small, self.long, self.middle, self.send_button, self.stop_button, self.call_button, self.mind_button, self.settings_button, self.close_button, self.power_button):
            row.addWidget(item)
        return self.controls

    def part(self, top=0, bottom=16, gap=12):
        box = QWidget()
        column = QVBoxLayout(box)
        column.setContentsMargins(22, top, 22, bottom)
        column.setSpacing(gap)
        box.hide()
        return box, column

    def build_call(self):
        self.calling = QWidget()
        row = QHBoxLayout(self.calling)
        row.setContentsMargins(22, 0, 12, 12)
        row.setSpacing(10)
        self.length = self.label("time", 0)
        self.length.setFixedWidth(52)
        self.mine, self.theirs = Wave(22, 2.5, "Your side"), Wave(22, 2.5, "Their side")
        row.addWidget(self.length)
        self.sides = self.label("small", 0), self.label("small", 0)
        for words, wave in zip(self.sides, (self.mine, self.theirs)):
            wave.setFixedHeight(22)
            row.addWidget(words)
            row.addWidget(wave, 1)
        self.board_button = Press("Show what's decided and what's open", lambda: self.on_call and self.noted.emit(str(self.on_call.path)), words="Board", size=32)
        self.end_button = Press("End and write the notes", lambda: (self.mind if self.minding() else self.call).emit(), words="End call", size=32)
        row.addWidget(self.board_button)
        row.addWidget(self.end_button)
        self.calling.hide()
        return self.calling

    def build_alarm(self):
        self.alarm, column = self.part()
        self.alarm_words = self.label("alarm")
        column.addWidget(self.alarm_words)
        row = QHBoxLayout()
        row.setSpacing(8)
        row.addWidget(Press("Remind me again in 10 minutes", self.snooze_alarm, words="10 more minutes"), 1)
        row.addWidget(Press("Done", self.finish_alarm, words="Done", main=True), 1)
        column.addLayout(row)
        return self.alarm

    def build_reply(self):
        self.reply, column = self.part()
        column.setSpacing(6)
        self.heard, self.message, self.detail = self.label("heard"), self.label("message"), QPlainTextEdit(readOnly=True)
        self.detail.setObjectName("detail")
        self.detail.setAccessibleName("What will be sent")
        self.detail.setFocusPolicy(Qt.ClickFocus)
        self.detail.setVerticalScrollBarPolicy(Qt.ScrollBarAsNeeded)
        self.detail.setFixedWidth(INSIDE)
        self.detail.hide()
        for item in (self.heard, self.message, self.detail):
            column.addWidget(item)
        self.choice_box = QWidget()
        self.choices = QVBoxLayout(self.choice_box)
        self.choices.setContentsMargins(0, 8, 0, 0)
        self.choices.setSpacing(8)
        column.addWidget(self.choice_box)
        return self.reply

    def build_note(self):
        self.note = self.label("note", WIDTH)
        self.note.setContentsMargins(22, 0, 22, 16)
        self.note.hide()
        return self.note

    def shape(self):
        wide, tall = self.motion.value("wide"), self.motion.value("tall")
        return QRectF((self.width() - wide) / 2, SHADOW, wide, max(TALL, tall))

    def reshape(self):
        shape = self.shape()
        needed = math.ceil(max(shape.height(), self.motion.springs["tall"].goal)) + 2 * SHADOW + 6
        if needed > self.height() or not self.motion.springs["tall"].moving() and needed != self.height():
            self.setFixedSize(WIDTH + 2 * SHADOW + 24, needed)
        self.body.setGeometry(shape.toRect())
        self.inner.move((self.body.width() - self.inner.width()) // 2, 0)
        if self.glass.shown:
            self.glass.follow()
        self.update()

    def notice(self, text):
        self.fill_label(self.note, text)
        self.note_timer.start()
        self.set_compact(False)
        self.come_back()

    def status_line(self):
        return {"ready": "Listening" if self.hearing else "Not listening", "working": self.message.text() if self.questioning else self.status.text()}.get(self.state, self.status.text()) or "Working"

    def minding(self):
        return bool(self.on_call) and self.on_call.kind == "mastermind"

    def hint(self):
        key = self.settings["talk_key"]
        self.mic_button.rename(f"Turn listening {'off' if self.hearing else 'on'} ({key})")
        self.call_button.rename("End call mode" if self.on_call and not self.minding() else "Start call mode")
        self.mind_button.rename("End masterminding" if self.minding() else "Start masterminding")
        self.composer.setPlaceholderText(("Say or type an answer" if self.hearing else "Type an answer") if self.questioning else "Say \"Zephyr\" to ask me, or type" if self.minding() else "Say \"Zephyr\" first, or type a task" if self.on_call else f"Type a task, or tap {key} to talk")

    def restyle(self):
        c = self.colors = THEMES[self.settings["theme"]]
        self.setStyleSheet(f"""
            QWidget {{ {FONT}; font-size: 14px; color: {c['text']}; background: transparent; }}
            QLabel#status {{ color: {c['second']}; padding-left: 8px; font-weight: 500; }}
            QLabel#heard {{ font-size: 13px; color: {c['muted']}; }}
            QLabel#small {{ font-size: 12px; color: {c['muted']}; }}
            QLabel#time {{ font-size: 13px; font-weight: 600; color: {c['strong']}; }}
            QLabel#note {{ font-size: 13px; color: {c['strong']}; }}
            QLabel#message {{ font-size: 15px; font-weight: 500; }}
            QLabel#alarm {{ font-size: 18px; font-weight: 600; }}
            QPlainTextEdit#detail {{ background: {c['raised']}; border: 0; border-radius: 14px; padding: 8px 10px; font-size: 14px; selection-background-color: {ACCENT}; selection-color: {ON_ACCENT}; }}
            QLineEdit {{ background: transparent; border: 0; placeholder-text-color: {c['muted']}; padding: 0 8px; selection-background-color: {ACCENT}; selection-color: {ON_ACCENT}; }}
            QScrollBar:vertical {{ background: transparent; width: 8px; margin: 4px 2px; }}
            QScrollBar::handle:vertical {{ background: {c['press']}; border-radius: 2px; min-height: 28px; }}
            QScrollBar::add-line, QScrollBar::sub-line, QScrollBar::add-page, QScrollBar::sub-page {{ background: transparent; height: 0; }}
            QToolTip {{ background: {c['base']}; color: {c['text']}; border: 1px solid {c['line']}; padding: 5px; font-size: 12px; }}
        """)
        self.hint()
        self.update()

    def set_hearing(self, on):
        self.hearing = on
        self.mic_button.change(on=on)
        self.wave.clear()
        self.small.clear()
        self.long.clear()
        self.talking = self.talking and on
        self.energy = 0.0
        self.hint()
        self.set_state(self.state, self.status.text())

    def hear(self, level):
        self.wave.feed(level)
        self.small.feed(level)
        self.long.feed(level)
        if self.on_call:
            self.mine.feed(level)
        loud = min(1.0, math.sqrt(level) * 2.2)
        self.energy += (loud - self.energy) * (0.5 if loud > self.energy else 0.12)
        if abs(self.energy - self.painted_energy) > 0.02:
            self.update()

    def set_call(self, call):
        self.on_call = call
        self.keep_until = 0.0
        self.call_button.change(on=bool(call) and not self.minding())
        self.mind_button.change(on=self.minding())
        for words, name in zip(self.sides, ("Here", "Call") if self.minding() else ("You", "Them")):
            words.setText(name)
        self.board_button.setVisible(self.minding())
        self.end_button.change(words="End" if self.minding() else "End call")
        self.mine.clear()
        self.theirs.clear()
        self.calling.setVisible(bool(call))
        self.clock.start() if call else self.clock.stop()
        self.tell_time()
        self.hint()
        self.set_compact(False)
        if call:
            self.come_back()
        self.reply_timer.start()

    def tell_time(self):
        if self.on_call:
            spent = int(self.on_call.length())
            self.length.setText(f"{spent // 3600}:{spent % 3600 // 60:02}:{spent % 60:02}" if spent >= 3600 else f"{spent // 60}:{spent % 60:02}")

    def show_alarm(self, text):
        self.alarms += [text] if text not in self.alarms else []
        self.next_alarm()

    def next_alarm(self):
        self.fill_label(self.alarm_words, self.alarms[0] if self.alarms else "")
        self.alarm.setVisible(bool(self.alarms))
        self.set_compact(False)
        if self.alarms:
            self.come_back()
        self.reply_timer.start()

    def finish_alarm(self):
        self.alarms = self.alarms[1:]
        self.next_alarm()

    def snooze_alarm(self):
        if self.alarms:
            self.snoozed.emit(self.alarms[0])
            self.finish_alarm()

    def show_middle(self):
        typing = self.isActiveWindow() or bool(self.composer.text())
        if self.state == "ready" and not self.questioning:
            self.middle.setCurrentWidget(self.wave if self.hearing and not typing else self.composer)

    def set_state(self, state, text=""):
        self.state = state
        busy = state in ("working", "starting") and not self.questioning
        if busy:
            self.status.setText(self.status.fontMetrics().elidedText(text, Qt.ElideRight, WIDTH - 310))
            self.middle.setCurrentWidget(self.status)
        else:
            self.middle.setCurrentWidget(self.composer)
            self.show_middle()
        if busy and lively():
            self.shine.start()
        else:
            self.shine.stop()
        self.refresh_buttons()
        self.set_compact(False)

    def refresh_buttons(self):
        busy, typed = self.state == "working", bool(self.composer.text().strip())
        self.stop_button.setVisible(busy and not self.compact)
        self.send_button.setVisible(typed and not self.compact and self.state != "starting")
        self.mic_button.setEnabled(self.state != "starting")
        self.call_button.setEnabled(self.state != "starting" and not self.minding())
        self.mind_button.setEnabled(self.state != "starting" and (self.minding() or not self.on_call))

    def set_compact(self, compact):
        self.compact = compact
        for item in (self.middle, self.settings_button, self.call_button, self.mind_button, self.close_button, self.power_button):
            item.setVisible(not compact)
        self.small.setVisible(compact and not self.talking)
        self.long.setVisible(compact and self.talking)
        self.refresh_buttons()
        self.settle()

    def put_away(self, on):
        if on != self.tucked:
            self.tucked = on
            self.put_down.emit(on)

    def tuck(self):
        self.put_away(True)
        self.give_focus_back()
        self.fly_off()

    def nest(self):
        spot = QRectF(self.perch())
        if spot.isEmpty():
            corner = QApplication.primaryScreen().geometry().bottomRight()
            spot = QRectF(corner.x() - 260, corner.y() - 32, 24, 24)
        side = min(24.0, spot.width(), spot.height())
        return QRectF(spot.center().x() - side / 2, spot.center().y() - side / 2, side, side)

    def fly_off(self):
        if self.away:
            return
        self.away, self.keep_until = True, 0.0
        for timer in (self.reply_timer, self.note_timer, self.shrinking):
            timer.stop()
        if self.isVisible() and lively():
            body = self.shape().translated(QPointF(self.pos())).toRect()
            screen = QApplication.screenAt(body.center()) or self.screen()
            corner = body.topLeft() - screen.geometry().topLeft()
            self.flight = self.flight or Flight()
            self.flight.go(screen.grabWindow(0, corner.x(), corner.y(), body.width(), body.height()), QRectF(body), self.nest(), RADIUS, True)
        elif self.flight:
            self.flight.cancel()
        self.hide()
        self.note.hide()
        if not self.questioning:
            self.reply.hide()
        self.set_compact(False)

    def come_back(self, at_once=False):
        if not self.away:
            return
        self.away = False
        self.set_compact(False)
        self.reply_timer.start()
        if at_once or not lively():
            if self.flight:
                self.flight.cancel()
            self.show()
            return
        body = self.shape()
        self.flight = self.flight or Flight()
        self.flight.go(self.portrait(body), body.translated(QPointF(self.pos())), self.nest(), RADIUS, False, self.show)

    def portrait(self, body):
        ratio = self.devicePixelRatioF()
        picture = QPixmap(round(body.width() * ratio), round(body.height() * ratio))
        picture.setDevicePixelRatio(ratio)
        picture.fill(Qt.transparent)
        brush = QPainter(picture)
        paint_glass(brush, QRectF(0, 0, body.width(), body.height()), RADIUS, self.colors, False)
        brush.drawPixmap(QPointF(0, 0), self.inner.grab())
        brush.end()
        return picture

    def reopen(self):
        self.put_away(False)
        self.come_back()

    def set_talking(self, on):
        if on == self.talking:
            return
        self.talking = on
        if on:
            self.long.clear()
        if self.compact:
            self.set_compact(True)
        elif on and self.reply.isVisible() and self.message.text():
            self.shrinking.start(round(1000 * max(LINGER, self.read_by - time.monotonic())))
        elif on:
            self.shrink()

    def shrink(self):
        if self.talking and not self.compact and self.can_shrink():
            self.reply.hide()
            self.set_compact(True)

    def can_shrink(self):
        busy = self.state != "ready" or self.questioning or self.on_call or self.alarms or self.note.isVisible()
        return not (busy or self.isActiveWindow() or self.composer.text() or self.underMouse())

    def fold(self):
        if self.away:
            return
        if self.underMouse() or self.isActiveWindow() or self.note.isVisible() or time.monotonic() < self.keep_until:
            self.reply_timer.start()
        elif self.state == "ready" and not self.questioning and not self.alarms:
            self.reply.hide()
            self.fly_off() if self.tucked else self.set_compact(not self.on_call)

    def join_in(self, text):
        if self.questioning:
            if text and text != "Thinking":
                self.notice(text)
            return
        self.say(text, heard="Masterminding" if text else "")
        self.keep_until = time.monotonic() + (min(75, max(14, len(text.split()) * 0.7)) if text else 0)

    def say(self, text, heard=None, choices=(), detail=""):
        self.keep_until, self.read_by = 0.0, time.monotonic() + min(8, max(4, len(text.split()) * 0.3))
        self.shrinking.stop()
        while self.choices.count():
            old = self.choices.takeAt(0).widget()
            old.hide()
            old.deleteLater()
        self.fill_label(self.heard, self.heard.text() if heard is None else heard)
        self.fill_label(self.message, text)
        self.detail.setPlainText(detail)
        self.detail.setVisible(bool(detail))
        if detail:
            lines = QFontMetrics(self.detail.font()).boundingRect(0, 0, INSIDE - 40, 9000, Qt.TextWordWrap, detail).height()
            self.detail.setFixedHeight(max(44, min(190, lines + 30)))
        decided = [c.lower() for c in choices] == ["yes", "no"]
        self.offer([Press(choice, lambda chosen=choice: self.answered.emit(chosen), words=choice, main=decided and choice.lower() == "yes") for choice in (reversed(choices) if decided else choices)])
        self.reply.setVisible(bool(text or self.heard.text()))
        self.settle()
        if text:
            self.come_back()
        self.reply_timer.start()

    def offer(self, buttons, fill=True):
        gap, widest = self.choices.spacing(), max((button.needed() for button in buttons), default=0)
        together = sum(button.needed() + gap for button in buttons) - gap <= INSIDE
        across = len(buttons) if together else 2 if 2 * widest + gap <= INSIDE else 1
        for start in range(0, len(buttons), max(1, across)):
            line = QWidget()
            row = QHBoxLayout(line)
            row.setContentsMargins(0, 0, 0, 0)
            row.setSpacing(gap)
            for button in buttons[start:start + across]:
                row.addWidget(button, int(fill))
            if not fill:
                row.addStretch()
            self.choices.addWidget(line)
        self.choice_box.setVisible(bool(buttons))
        self.choice_box.setFixedHeight(self.choices.count() * (buttons[0].height() + gap) if buttons else 0)
        self.reply.layout().invalidate()

    def show_notes(self, text, path, about="Call notes"):
        self.say(text, heard=about)
        if path:
            buttons = [Press("Read notes", lambda: self.noted.emit(path), words="Read notes", main=about == "Call notes")]
            if about != "Call notes":
                buttons.insert(0, Press("Copy a full brief for another AI", lambda: self.briefed.emit(path), words="Copy brief", main=True))
            self.offer(buttons, fill=False)
            self.settle()

    def ask(self, question, choices, detail=""):
        self.questioning = True
        self.hint()
        self.set_state("working")
        self.say(question, choices=choices, detail=detail)

    def end_question(self):
        self.questioning = False
        self.hint()

    def send(self):
        text = self.composer.text().strip()
        if not text or self.state == "starting":
            return
        self.composer.clear()
        self.give_focus_back()
        (self.answered if self.questioning else self.asked).emit(text)

    def summon(self):
        if self.isActiveWindow():
            self.give_focus_back()
            self.fold()
            return
        self.put_away(False)
        self.come_back(at_once=True)
        self.show()
        self.set_compact(False)
        self.take_focus(self.composer)

    def take_focus(self, target):
        now = win32gui.GetForegroundWindow()
        if now != int(self.winId()):
            self.previous = now
        self.windowHandle().setFlag(Qt.WindowDoesNotAcceptFocus, False)
        self.activateWindow()
        bring_forward(int(self.winId()))
        if target is self.composer and self.middle.currentWidget() is self.wave:
            self.middle.setCurrentWidget(self.composer)
        target.setFocus()
        self.reply_timer.start()

    def give_focus_back(self):
        self.windowHandle().setFlag(Qt.WindowDoesNotAcceptFocus, True)
        if self.isActiveWindow() and self.previous and win32gui.IsWindow(self.previous):
            win32gui.SetForegroundWindow(self.previous)

    def eventFilter(self, target, event):
        if event.type() == QEvent.MouseButtonPress and not self.isActiveWindow():
            self.take_focus(self.composer)
        if event.type() == QEvent.MouseButtonPress and event.button() == Qt.LeftButton and not self.composer.text():
            self.held = self.pointer_spot()
        elif event.type() == QEvent.MouseMove and self.held is not None:
            if not self.dragging and (self.pointer_spot() - self.held).manhattanLength() > 5:
                self.drag()
            self.mouseMoveEvent(event)
            return True
        elif event.type() == QEvent.MouseButtonRelease:
            self.held = None
            self.mouseReleaseEvent(event)
        return super().eventFilter(target, event)

    def changeEvent(self, event):
        if event.type() == QEvent.ActivationChange and not self.isActiveWindow() and self.windowHandle():
            self.windowHandle().setFlag(Qt.WindowDoesNotAcceptFocus, True)
            self.show_middle()
        super().changeEvent(event)

    def keyPressEvent(self, event):
        if event.key() == Qt.Key_Escape:
            self.give_focus_back()
        else:
            super().keyPressEvent(event)

    def enterEvent(self, _):
        if self.compact:
            self.set_compact(False)
            self.reply_timer.start()

    def settle(self):
        parts = [self.column.itemAt(place).widget() for place in range(self.column.count())]
        for part in parts:
            if part.layout():
                part.layout().activate()
        wide = 36 + (LONG if self.talking else SMALL) + 24 if self.compact else WIDTH
        tall = sum(part.height() if part is self.note else part.sizeHint().height() if part is not self.controls else TALL for part in parts if not part.isHidden())
        self.inner.resize(wide, tall)
        self.column.activate()
        still = not self.isVisible()
        self.motion.aim("wide", wide, still)
        self.motion.aim("tall", tall, still)
        self.reshape()
        if self.dragging or still:
            return
        place = self.settings["place"]
        gap = lambda s: abs(place[0] - max(s.geometry().left(), min(place[0], s.geometry().right()))) + abs(place[1] - max(s.geometry().top(), min(place[1], s.geometry().bottom())))
        screen = min(QApplication.screens(), key=gap) if place else None
        screen = screen if screen and gap(screen) < 300 else None
        area = (screen or QApplication.primaryScreen()).availableGeometry()
        middle, top = place if screen else (area.center().x(), area.top())
        left = min(max(area.left() + DOWN, middle - wide / 2), area.right() - DOWN - wide)
        top = max(area.top(), min(top, area.bottom() - tall - 2 * DOWN)) + DOWN
        self.rest_at = QPoint(int(left + wide / 2 - self.width() / 2), int(top - SHADOW))
        if not self.carried:
            self.move(self.rest_at)

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            self.drag()

    def mouseDoubleClickEvent(self, event):
        if event.button() == Qt.LeftButton:
            self.put(None)

    def mouseMoveEvent(self, event):
        if self.dragging and event.buttons() & Qt.LeftButton:
            self.move(self.from_spot + self.pointer_spot() - self.grip)
        elif self.dragging:
            self.drop()

    def mouseReleaseEvent(self, event):
        if self.dragging and event.button() == Qt.LeftButton:
            self.drop()

    def pointer_spot(self):
        return QCursor.pos()

    def drag(self):
        self.dragging, self.from_spot, self.grip = True, self.pos(), self.pointer_spot()

    def drop(self):
        self.dragging = False
        if (self.pos() - self.from_spot).manhattanLength() < 4:
            self.settle()
            return
        middle, top = self.x() + self.width() // 2, self.y() + SHADOW - DOWN
        home = QApplication.primaryScreen().availableGeometry()
        near = abs(middle - home.center().x()) < 40 and abs(top - home.top()) < 30
        self.put(None if near else [middle, top])

    def put(self, place):
        self.settings["place"] = place
        save_settings(self.settings)
        self.settle()

    def put_at(self, spot, name, rects):
        here, among = monitor_of(int(self.winId())), monitors()
        chosen, room = pick(name, here) if name and name != "there" else here, None
        for rect in rects:
            on = next((m for m in among if inside_of(rect, m.rect)), here)
            if name == "there" or on == here:
                chosen, room = on, rect
                break
        screen, half = self.screen_of(chosen), WIDTH // 2 + DOWN
        area, tall = screen.availableGeometry(), round(self.motion.springs["tall"].goal)
        edges = [area.left(), area.top(), area.right(), area.bottom()]
        if room:
            start, scale = screen.geometry().topLeft(), screen.devicePixelRatio()
            seen = [start.x() + (room[0] - start.x()) / scale, start.y() + (room[1] - start.y()) / scale, start.x() + (room[2] - start.x()) / scale, start.y() + (room[3] - start.y()) / scale]
            edges = [round(max(a, b) if n < 2 else min(a, b)) for n, (a, b) in enumerate(zip(edges, seen))]
        at_edge = "left" in spot and edges[0] == area.left() or "right" in spot and edges[2] == area.right()
        self.put(spot_in(spot, edges, tall, 0 if at_edge else half))

    def screen_of(self, monitor):
        return next((s for s in QApplication.screens() if s.geometry().topLeft() == QPoint(*monitor.rect[:2])), QApplication.primaryScreen())

    def put_on(self, name):
        if isinstance(name, tuple):
            self.put_at(*name)
            return
        if not name:
            self.put(None)
            return
        chosen = pick(name, monitor_of(int(self.winId())))
        area = self.screen_of(chosen).availableGeometry()
        self.put(None if chosen.main else [area.center().x(), area.top()])

    def showEvent(self, event):
        super().showEvent(event)
        place = self.settings["place"]
        if place and not any(s.geometry().contains(place[0], place[1] + 30) for s in QApplication.screens()):
            self.settings["place"] = None
        self.settle()

    def paintEvent(self, _):
        self.painted_energy = self.energy if self.hearing else 0.0
        paint_panel(self, self.shape(), RADIUS, SHADOW, self.painted_energy, time.monotonic() * 0.45 % 1 if self.shine.isActive() else None)
