import math
import time
from pathlib import Path

import win32api
import win32con
import win32gui
from PySide6.QtCore import QByteArray, QPoint, QPointF, QRect, QRectF, QSize, Qt
from PySide6.QtGui import QColor, QFont, QFontDatabase, QIcon, QLinearGradient, QPainter, QPainterPath, QPainterPathStroker, QPen, QPixmap, QRadialGradient, QRegion
from PySide6.QtSvg import QSvgRenderer
from PySide6.QtWidgets import QHBoxLayout, QLabel, QPushButton, QWidget

from glass import Glass, allowed, paint_panel
from motion import lively
from pc import along, cloaked, owner_of

ACCENT, BRIGHT, ON_ACCENT = "#e07a53", "#ff9d72", "#24110a"
THEMES = {
    "Dark": {"base": "#1f1a18", "glass": "#b31a1412", "sheen": "#1cffffff", "rim": "#6bfff0e6", "glow": "#2effffff", "raised": "#17ffffff", "press": "#2bffffff", "line": "#1cffe9dd", "text": "#fbf7f4", "second": "#e6dcd6", "muted": "#cbbfb8", "faint": "#978b84", "strong": "#ffb596", "accent": ACCENT, "bright": BRIGHT},
    "Light": {"base": "#fbf7f3", "glass": "#c4fdf9f5", "sheen": "#80ffffff", "rim": "#e6ffffff", "glow": "#b3ffffff", "raised": "#0f3a1c0c", "press": "#1f3a1c0c", "line": "#213a1c0c", "text": "#1e1512", "second": "#43352f", "muted": "#57463e", "faint": "#95867e", "strong": "#8a3312", "accent": "#e8895f", "bright": "#e0703f"},
}
ICONS = {
    "mic": '<path d="M12 19v3"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><rect x="9" y="2" width="6" height="13" rx="3"/>',
    "stop": '<rect x="6" y="6" width="12" height="12" rx="2"/>',
    "close": '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
    "send": '<path d="m5 12 7-7 7 7"/><path d="M12 19V5"/>',
    "settings": '<path d="M4 8h10M18 8h2M4 16h2M10 16h10"/><circle cx="16" cy="8" r="2"/><circle cx="8" cy="16" r="2"/>',
    "screen": '<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8M12 17v4"/>',
    "memory": '<path d="M6 3h12a1 1 0 0 1 1 1v17l-7-4-7 4V4a1 1 0 0 1 1-1z"/>',
    "usage": '<path d="M4 20V10M12 20V4M20 20v-7"/>',
    "account": '<circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/>',
    "keyboard": '<rect x="2" y="6" width="20" height="12" rx="2"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M8 14h8"/>',
    "power": '<path d="M12 3v9"/><path d="M6.3 7a8 8 0 1 0 11.4 0"/>',
    "check": '<path d="m5 12 5 5L20 7"/>',
    "home": '<path d="M5 4h14"/><path d="m6 14 6-6 6 6"/><path d="M12 8v12"/>',
    "minimize": '<path d="M6 12h12"/>',
    "call": '<path d="M6.6 3.5h2.6l1.5 4.3-2 1.5a12 12 0 0 0 6 6l1.5-2 4.3 1.5v2.6a2.6 2.6 0 0 1-2.8 2.6A16.7 16.7 0 0 1 4 6.3a2.6 2.6 0 0 1 2.6-2.8z"/>',
    "mind": '<path d="M12 18V5"/><path d="M15 13a4.17 4.17 0 0 1-3-4 4.17 4.17 0 0 1-3 4"/><path d="M17.6 6.5A3 3 0 1 0 12 5a3 3 0 1 0-5.6 1.5"/><path d="M18 5.1a4 4 0 0 1 2.5 5.8"/><path d="M18 18a4 4 0 0 0 2-7.5"/><path d="M20 17.5A4 4 0 1 1 12 18a4 4 0 1 1-8-.5"/><path d="M6 18a4 4 0 0 1-2-7.5"/><path d="M6 5.1a4 4 0 0 0-2.5 5.8"/>',
    "bell": '<path d="M6 9a6 6 0 0 1 12 0c0 6 2.5 7 2.5 7h-17S6 15 6 9z"/><path d="M10 20a2.2 2.2 0 0 0 4 0"/>',
    "history": '<path d="M3.5 12a8.5 8.5 0 1 0 2.6-6.1L3.5 8.5"/><path d="M3.5 4v4.5H8"/><path d="M12 7.5V12l3 2"/>',
    "back": '<path d="m14.5 6-6 6 6 6"/>',
    "next": '<path d="m9.5 6 6 6-6 6"/>',
    "down": '<path d="m6 9 6 6 6-6"/>',
}
FONT = "font-family: 'Inter', 'Segoe UI'"
POINTER, TIP, drawn = 40, 8, {}
SHAPE = (7.6, 20.4), (10.6, 12.3), (18.6, 9)
FADE, ARRIVE, TUBE, HALO = 0.5, 0.45, 6, 20
PASSING_BY = {"#32768", "tooltips_class32"}
FLOATING = Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.Tool | Qt.WindowDoesNotAcceptFocus


def load_fonts():
    for path in sorted((Path(__file__).parent / "fonts").glob("*.ttf")):
        QFontDatabase.addApplicationFont(str(path))


def icon(name, color):
    svg = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{color}" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">{ICONS[name]}</svg>'
    picture = QPixmap(54, 54)
    picture.fill(Qt.transparent)
    brush = QPainter(picture)
    QSvgRenderer(QByteArray(svg.encode())).render(brush)
    brush.end()
    picture.setDevicePixelRatio(3)
    return QIcon(picture)


def bring_forward(hwnd):
    for flags in (0, 2):
        win32api.keybd_event(0x87, 0, flags, 0)
    try:
        win32gui.SetForegroundWindow(hwnd)
    except win32gui.error:
        pass


def hidden_by(hwnd):
    left, top, right, bottom = win32gui.GetWindowRect(hwnd)
    mine, above = owner_of(hwnd), hwnd
    for _ in range(200):
        above = win32gui.GetWindow(above, win32con.GW_HWNDPREV)
        if not above:
            return 0
        if not win32gui.IsWindowVisible(above) or owner_of(above) == mine or win32gui.GetClassName(above) in PASSING_BY or cloaked(above):
            continue
        x1, y1, x2, y2 = win32gui.GetWindowRect(above)
        if x1 < right and x2 > left and y1 < bottom and y2 > top:
            return above
    return 0


def stay_in_front(hwnd):
    try:
        if not win32gui.IsWindowVisible(hwnd) or win32gui.IsIconic(hwnd):
            return False
        if win32gui.GetWindowLong(hwnd, win32con.GWL_EXSTYLE) & win32con.WS_EX_TOPMOST and not hidden_by(hwnd):
            return False
        win32gui.SetWindowPos(hwnd, win32con.HWND_TOPMOST, 0, 0, 0, 0, win32con.SWP_NOMOVE | win32con.SWP_NOSIZE | win32con.SWP_NOACTIVATE)
        return True
    except win32gui.error:
        return False


def menu_style(c):
    return f"""
        QMenu {{ background: {c['glass' if allowed() else 'base']}; color: {c['text']}; border: 1px solid {c['glow']}; border-radius: 12px; padding: 6px; {FONT}; font-size: 13px; }}
        QMenu::item {{ padding: 8px 28px 8px 10px; border-radius: 6px; }}
        QMenu::item:selected {{ background: {c['raised']}; }}
        QMenu::item:disabled {{ color: {c['muted']}; background: transparent; }}
        QMenu::icon {{ padding-left: 8px; }}
        QMenu::separator {{ height: 1px; background: {c['line']}; margin: 6px 4px; }}
    """


def soften(menu):
    menu.setWindowFlags(menu.windowFlags() | Qt.FramelessWindowHint | Qt.NoDropShadowWindowHint)
    menu.setAttribute(Qt.WA_TranslucentBackground)
    menu.glass = Glass(menu, 0, 12)
    return menu


def pointer_path():
    path = QPainterPath(QPointF(0, 0))
    for x, y in ((0, 21), (5.6, 16.2), (9.4, 25), (13.2, 23.4), (9.5, 14.8), (16.6, 14.4)):
        path.lineTo(x, y)
    path.closeSubpath()
    return path


def paint_pointer(brush, spot, scale=1.0, outline="white"):
    brush.save()
    brush.translate(spot)
    brush.scale(scale, scale)
    brush.setPen(QPen(QColor(outline), 2.2, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
    brush.setBrush(QColor(ACCENT))
    brush.drawPath(pointer_path())
    brush.restore()


def glass_pointer(ratio):
    if ratio in drawn:
        return drawn[ratio]
    picture = QPixmap(round(POINTER * ratio), round(POINTER * ratio))
    picture.setDevicePixelRatio(ratio)
    picture.fill(Qt.transparent)
    round_off = QPainterPathStroker()
    round_off.setWidth(2.6)
    round_off.setJoinStyle(Qt.RoundJoin)
    slim = QPainterPath(QPointF(1.6, 1.8))
    for x, y in SHAPE:
        slim.lineTo(x, y)
    slim.closeSubpath()
    body = slim.united(round_off.createStroke(slim)).simplified()
    brush = QPainter(picture)
    brush.setRenderHint(QPainter.Antialiasing)
    brush.translate(TIP, TIP)
    brush.setBrush(Qt.NoBrush)
    brush.translate(0, 1.5)
    for width in range(8, 0, -2):
        brush.setPen(QPen(QColor(30, 10, 4, 13), width, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
        brush.drawPath(body)
    brush.translate(0, -1.5)
    brush.setCompositionMode(QPainter.CompositionMode_Clear)
    brush.fillPath(body, Qt.black)
    brush.setCompositionMode(QPainter.CompositionMode_SourceOver)
    fill = QLinearGradient(QPointF(0, 0), QPointF(13, 18))
    for spot, color in ((0, "#a8ffc2a4"), (0.45, "#b8f3946b"), (1, "#ccdc6a40")):
        fill.setColorAt(spot, QColor(color))
    brush.fillPath(body, fill)
    brush.setClipPath(body)
    shine = QRadialGradient(QPointF(3, 3), 12)
    shine.setColorAt(0, QColor(255, 255, 255, 165))
    shine.setColorAt(1, QColor(255, 255, 255, 0))
    brush.fillPath(body, shine)
    brush.setClipping(False)
    rim = QLinearGradient(QPointF(0, 0), QPointF(12, 18))
    for spot, strength in ((0, 255), (0.5, 215), (1, 235)):
        rim.setColorAt(spot, QColor(255, 250, 246, strength))
    brush.setPen(QPen(rim, 1, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
    brush.drawPath(body)
    brush.end()
    drawn[ratio] = picture
    return picture


def paint_ripple(brush, spot, part):
    away, reach = (1 - part) ** 1.5, 5 + 17 * (1 - (1 - part) ** 3)
    glass = QRadialGradient(spot, reach)
    for place, strength in ((0, 0.05), (0.7, 0.16), (1, 0.42)):
        tint = QColor(BRIGHT)
        tint.setAlphaF(strength * away)
        glass.setColorAt(place, tint)
    brush.setBrush(glass)
    brush.setPen(QPen(QColor(255, 250, 246, round(230 * away)), 1.1))
    brush.drawEllipse(spot, reach, reach)


def pointer_icon():
    picture = QPixmap(64, 64)
    picture.fill(Qt.transparent)
    brush = QPainter(picture)
    brush.setRenderHint(QPainter.Antialiasing)
    paint_pointer(brush, QPointF(14, 6), 2.05)
    brush.end()
    return QIcon(picture)


class Pointer:
    def __init__(self, spot):
        self.spot = self.start = self.goal = spot
        self.began, self.seconds, self.bend = 0.0, 0.0, 0.0
        self.active, self.moving, self.pressed = False, False, None

    def travel(self, goal, seconds, straight):
        self.start, self.goal, self.began, self.seconds = self.spot, goal, time.monotonic(), seconds
        self.bend = 0.0 if straight else min(0.08, 40 / max(1, math.dist(self.start, goal)))
        self.active = self.moving = True

    def press(self):
        self.pressed = time.monotonic()

    def ring(self):
        return min(1.0, (time.monotonic() - self.pressed) / 0.38) if self.pressed else 1.0

    def tick(self):
        if self.moving:
            part = (time.monotonic() - self.began) / self.seconds if self.seconds else 1
            self.spot = along(self.start, self.goal, part, self.bend)
            self.moving = part < 1
        if self.pressed and self.ring() == 1:
            self.pressed = None
        return self.moving or bool(self.pressed)


class Overlay(QWidget):
    def __init__(self, screen, pointer):
        super().__init__(None, FLOATING | Qt.WindowTransparentForInput)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.setScreen(screen)
        self.setGeometry(screen.geometry())
        self.origin, self.scale = screen.geometry().topLeft(), screen.devicePixelRatio()
        self.pointer, self.painted, self.shapes, self.shapes_until, self.drawn_at, self.settling = pointer, QRect(), [], 0.0, 0.0, False

    def local(self, spot):
        return QPointF((spot[0] - self.origin.x()) / self.scale, (spot[1] - self.origin.y()) / self.scale)

    def place(self, shape, size):
        a, b = self.local(shape["a"]), self.local(shape["b"])
        if not self.rect().contains(a.toPoint()):
            return None
        wide, tall, edge = size.width(), size.height(), QRectF(a, b).normalized()
        if shape["kind"] == "circle":
            reach = min(shape.get("size") or 40, 600)
            edge.adjust(-reach, -reach, reach, reach)
        if not shape.get("text"):
            spot = QPointF(edge.right() - wide / 2, edge.top() - tall / 2)
        elif shape["kind"] == "arrow":
            spot = QPointF(a.x() - wide / 2, a.y() - 8 if a.y() >= b.y() else a.y() - tall + 8)
        elif shape["kind"] == "text":
            spot = QPointF(a.x() - wide / 2, a.y() - tall / 2)
        else:
            spot = QPointF(edge.center().x() - wide / 2, edge.bottom() - 4)
            if spot.y() + tall > self.height():
                spot.setY(edge.top() - tall + 4)
        spot = QPointF(max(0.0, min(spot.x(), self.width() - wide)), max(0.0, min(spot.y(), self.height() - tall)))
        return self.mapToGlobal(spot.toPoint())

    def draw(self, shapes):
        if not self.shapes or any(shape not in self.shapes for shape in shapes):
            self.drawn_at, self.shapes_until = time.monotonic(), time.monotonic() + 30
            self.settling = bool(shapes)
        self.shapes = shapes
        self.update()

    def finish(self, seconds):
        self.shapes_until = min(self.shapes_until, time.monotonic() + seconds)

    def strength(self):
        return max(0.0, min(1.0, (self.shapes_until - time.monotonic()) / FADE))

    def tick(self):
        spot = self.local(self.pointer.spot).toPoint()
        around = QRect(spot - QPoint(48, 48), QSize(96, 96)) & self.rect() if self.pointer.active else QRect()
        if around or self.painted:
            self.update(QRegion(around) + QRegion(self.painted))
        self.painted = around
        if self.shapes and time.monotonic() > self.shapes_until:
            self.draw([])
        changing = bool(self.shapes) and (self.strength() < 1 or self.settling)
        if changing:
            self.settling = self.arrival() < 1
            self.update()
        return changing

    def arrival(self):
        return min(1.0, (time.monotonic() - self.drawn_at) / ARRIVE) if lively() else 1.0

    def paintEvent(self, _):
        brush = QPainter(self)
        brush.setRenderHint(QPainter.Antialiasing)
        brush.setOpacity(self.strength())
        for shape in self.shapes:
            self.paint_shape(brush, shape)
        brush.setOpacity(1)
        if not self.pointer.active:
            return
        spot, ring = self.local(self.pointer.spot), self.pointer.ring()
        if ring < 1:
            paint_ripple(brush, spot, ring)
        brush.setRenderHint(QPainter.SmoothPixmapTransform)
        brush.translate(spot)
        size = 1 - 0.14 * math.sin(math.pi * min(1, ring * 1.6)) if ring < 0.625 else 1
        brush.scale(size, size)
        brush.drawPixmap(QPointF(-TIP, -TIP), glass_pointer(self.devicePixelRatioF()))

    def paint_shape(self, brush, shape):
        a, b = self.local(shape["a"]), self.local(shape["b"])
        line, part = QPainterPath(), 1 - (1 - self.arrival()) ** 3
        if shape["kind"] == "circle":
            radius = min(shape.get("size") or 40, 600)
            line.addEllipse(a, radius, radius)
        elif shape["kind"] == "box":
            line.addRoundedRect(QRectF(a, b).normalized(), 12, 12)
        elif shape["kind"] == "arrow":
            across = QPointF(b.y() - a.y(), a.x() - b.x()) * 0.16
            bend = (a + b) / 2 + across
            line.moveTo(a)
            line.quadTo(bend, b)
            angle = math.atan2(b.y() - bend.y(), b.x() - bend.x())
            head = QPainterPath(b + QPointF(math.cos(angle + 2.55), math.sin(angle + 2.55)) * 17)
            head.lineTo(b)
            head.lineTo(b + QPointF(math.cos(angle - 2.55), math.sin(angle - 2.55)) * 17)
        else:
            return
        if shape["kind"] != "arrow":
            paint_tint(brush, line, part)
        tube = QPainterPathStroker()
        tube.setWidth(TUBE)
        tube.setCapStyle(Qt.RoundCap)
        tube.setJoinStyle(Qt.RoundJoin)
        if part < 1:
            tube.setDashPattern([max(0.01, line.length() * part / TUBE), line.length()])
        glass = tube.createStroke(line)
        if shape["kind"] == "arrow" and part > 0.85:
            tube.setDashPattern(Qt.SolidLine)
            glass = glass.united(tube.createStroke(head))
        paint_tube(brush, glass.simplified())


def paint_tint(brush, line, part):
    area = line.boundingRect()
    tint = QRadialGradient(area.center(), max(area.width(), area.height()) / 2)
    for place, strength in ((0, 0.0), (0.6, 0.03), (1, 0.13)):
        color = QColor(BRIGHT)
        color.setAlphaF(strength * part)
        tint.setColorAt(place, color)
    brush.fillPath(line, tint)


def paint_tube(brush, glass):
    area = glass.boundingRect()
    brush.setBrush(Qt.NoBrush)
    brush.translate(0, 2)
    for width in range(11, 0, -2):
        brush.setPen(QPen(QColor(30, 10, 4, 11), width, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
        brush.drawPath(glass)
    brush.translate(0, -2)
    brush.setCompositionMode(QPainter.CompositionMode_Clear)
    brush.fillPath(glass, Qt.black)
    brush.setCompositionMode(QPainter.CompositionMode_SourceOver)
    fill, rim = QLinearGradient(area.topLeft(), area.bottomRight()), QLinearGradient(area.topLeft(), area.bottomRight())
    for place, color, strength in ((0, "#d0ffc2a4", 255), (0.5, "#d0f3946b", 190), (1, "#dcdc6a40", 235)):
        fill.setColorAt(place, QColor(color))
        rim.setColorAt(place, QColor(255, 250, 246, strength))
    brush.fillPath(glass, fill)
    brush.save()
    brush.setClipPath(glass)
    brush.translate(-0.8, -1.2)
    brush.setPen(QPen(QColor(255, 255, 255, 110), 1.8))
    brush.drawPath(glass)
    brush.restore()
    brush.setPen(QPen(rim, 1, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
    brush.drawPath(glass)


class Callout(QWidget):
    def __init__(self, text, colors, action):
        super().__init__(None, FLOATING)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_DeleteOnClose)
        self.colors, self.radius = colors, 16 if text else 14
        self.glass = Glass(self, HALO, self.radius)
        row = QHBoxLayout(self)
        row.setSpacing(8)
        if text:
            row.setContentsMargins(HALO + 14, HALO + 9, HALO + 8, HALO + 9)
            label = QLabel()
            label.setTextFormat(Qt.PlainText)
            label.setText(text)
            label.setStyleSheet(f"color: {colors['text']}; {FONT}; font-size: 14px; font-weight: 500;")
            label.ensurePolished()
            needed = label.fontMetrics().boundingRect(0, 0, 300, 900, Qt.TextWordWrap, text)
            label.setWordWrap(True)
            label.setFixedSize(needed.width() + 4, needed.height() + 2)
            row.addWidget(label)
        else:
            row.setContentsMargins(HALO + 2, HALO + 2, HALO + 2, HALO + 2)
        close = QPushButton()
        close.setFixedSize(24, 24)
        close.setIconSize(QSize(13, 13))
        close.setIcon(icon("close", colors["second"]))
        close.setAccessibleName("Remove highlight")
        close.setToolTip("Remove highlight")
        close.setStyleSheet(f"QPushButton {{ background: transparent; border: none; border-radius: 12px; }} QPushButton:hover {{ background: {colors['press']}; }}")
        close.clicked.connect(action)
        row.addWidget(close, 0, Qt.AlignTop)
        self.adjustSize()

    def show_at(self, spot):
        self.move(spot)
        self.show()
        self.destroyed.connect(lambda _=None, pane=self.glass.hwnd: pane and win32gui.IsWindow(pane) and win32gui.DestroyWindow(pane))

    def soften(self, strength):
        if self.glass.clear:
            self.glass.clear = False
            self.glass.show(False)
            self.update()
        self.setWindowOpacity(strength)

    def paintEvent(self, _):
        paint_panel(self, QRectF(self.rect()).adjusted(HALO, HALO, -HALO, -HALO), self.radius, HALO)
