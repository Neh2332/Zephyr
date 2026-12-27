import time

from PySide6.QtCore import QPointF, QRectF, Qt, QTimer
from PySide6.QtGui import QPainter, QPainterPath
from PySide6.QtWidgets import QWidget

from ui import FLOATING, pointer_icon

SECONDS, FADE = 0.46, 0.14


def smooth(part):
    part = min(1.0, max(0.0, part))
    return part * part * (3 - 2 * part)


def on_the_way(big, small, part):
    moved, shrunk = smooth(part) ** 1.35, smooth(part * 1.12)
    start, end = big.center(), small.center()
    middle = QPointF(start.x() + (end.x() - start.x()) * moved, start.y() + (end.y() - start.y()) * moved ** 1.25)
    wide = big.width() + (small.width() - big.width()) * shrunk
    tall = big.height() + (small.height() - big.height()) * shrunk
    return QRectF(middle.x() - wide / 2, middle.y() - tall / 2, wide, tall)


class Flight(QWidget):
    def __init__(self):
        super().__init__(None, FLOATING | Qt.WindowTransparentForInput)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.picture, self.big, self.small, self.radius = None, QRectF(), QRectF(), 0
        self.badge = pointer_icon().pixmap(64, 64)
        self.part, self.away, self.last, self.fading, self.landed = 0.0, True, 0.0, 0.0, None
        self.timer = QTimer(self, interval=7, timerType=Qt.PreciseTimer, timeout=self.tick)

    def go(self, picture, big, small, radius, away, landed=None):
        if not self.timer.isActive() or self.fading:
            self.part = 0.0 if away else 1.0
        self.picture, self.big, self.small, self.radius, self.away, self.landed, self.fading = picture, big, small, radius, away, landed, 0.0
        self.setFixedSize(round(big.width()) + 4, round(big.height()) + 4)
        self.last = time.monotonic()
        self.place()
        self.show()
        self.raise_()
        self.repaint()
        self.timer.start()

    def cancel(self):
        self.timer.stop()
        self.landed = None
        self.hide()

    def place(self):
        middle = on_the_way(self.big, self.small, self.part).center()
        self.move(round(middle.x() - self.width() / 2), round(middle.y() - self.height() / 2))

    def tick(self):
        now = time.monotonic()
        passed, self.last = min(0.03, now - self.last), now
        if self.fading:
            self.fading = max(0.0, self.fading - passed / FADE)
            if not self.fading:
                self.cancel()
            self.update()
            return
        self.part = min(1.0, max(0.0, self.part + (passed if self.away else -passed) / SECONDS))
        self.place()
        self.update()
        if self.part == (1.0 if self.away else 0.0):
            self.fading, landed, self.landed = 1.0, self.landed, None
            if landed:
                landed()
                self.raise_()

    def paintEvent(self, _):
        if self.picture is None:
            return
        now = on_the_way(self.big, self.small, self.part)
        now.moveCenter(QRectF(self.rect()).center())
        turned = smooth((self.part - 0.55) / 0.35)
        brush = QPainter(self)
        brush.setRenderHints(QPainter.Antialiasing | QPainter.SmoothPixmapTransform)
        brush.setOpacity((self.fading or 1.0) * (1 - turned))
        round_by = min(self.radius, now.width() / 2, now.height() / 2)
        outline = QPainterPath()
        outline.addRoundedRect(now, round_by, round_by)
        brush.setClipPath(outline)
        brush.drawPixmap(now, self.picture, QRectF(self.picture.rect()))
        brush.setClipping(False)
        side = max(20.0, min(now.width(), now.height()))
        spot = QRectF(0, 0, side, side)
        spot.moveCenter(now.center())
        brush.setOpacity((self.fading or 1.0) * turned)
        brush.drawPixmap(spot, self.badge, QRectF(self.badge.rect()))
