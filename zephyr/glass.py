import ctypes
import winreg
from ctypes import wintypes
from functools import lru_cache

import win32api
import win32con
import win32gui
from PIL import Image, ImageChops, ImageDraw, ImageFilter
from PySide6.QtCore import QEvent, QObject, QPointF, QRectF, Qt, QTimer
from PySide6.QtGui import QColor, QConicalGradient, QImage, QLinearGradient, QPainter, QPen, QPixmap, QRadialGradient

KIND = "ZephyrGlass"
FIXED = win32con.SWP_NOACTIVATE | win32con.SWP_NOOWNERZORDER | 0x400
user32 = ctypes.windll.user32
user32.SetWindowLongPtrW.argtypes, user32.SetWindowLongPtrW.restype = [wintypes.HWND, ctypes.c_int, ctypes.c_void_p], ctypes.c_void_p
registered = []


class Accent(ctypes.Structure):
    _fields_ = [("state", ctypes.c_int), ("flags", ctypes.c_int), ("color", ctypes.c_uint), ("animation", ctypes.c_int)]


class Attribute(ctypes.Structure):
    _fields_ = [("kind", ctypes.c_int), ("data", ctypes.POINTER(Accent)), ("size", ctypes.c_size_t)]


def allowed():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize") as key:
            return bool(winreg.QueryValueEx(key, "EnableTransparency")[0])
    except OSError:
        return True


def pane(topmost):
    if not registered:
        kind = win32gui.WNDCLASS()
        kind.lpszClassName, kind.hInstance = KIND, win32api.GetModuleHandle(None)
        kind.hbrBackground = win32gui.GetStockObject(win32con.BLACK_BRUSH)
        kind.lpfnWndProc = {win32con.WM_NCHITTEST: lambda *_: -1, win32con.WM_MOUSEACTIVATE: lambda *_: 3}
        registered.append(win32gui.RegisterClass(kind))
    style = win32con.WS_EX_TOOLWINDOW | win32con.WS_EX_NOACTIVATE | win32con.WS_EX_TRANSPARENT | (win32con.WS_EX_TOPMOST if topmost else 0)
    hwnd = win32gui.CreateWindowEx(style, KIND, "", win32con.WS_POPUP, 0, 0, 1, 1, 0, 0, win32api.GetModuleHandle(None), None)
    accent = Accent(3, 0, 0, 0)
    data = Attribute(19, ctypes.pointer(accent), ctypes.sizeof(accent))
    user32.SetWindowCompositionAttribute(wintypes.HWND(hwnd), ctypes.byref(data))
    return hwnd


class Glass(QObject):
    def __init__(self, target, margin, radius, body=None):
        super().__init__(target)
        self.target, self.margin, self.radius, self.body = target, margin, radius, body
        self.hwnd, self.size, self.shown, self.clear = 0, None, False, allowed()
        target.installEventFilter(self)

    def eventFilter(self, target, event):
        kind = event.type()
        if kind == QEvent.Hide or kind == QEvent.WindowStateChange and target.isMinimized():
            self.show(False)
        elif kind == QEvent.Show:
            self.clear = allowed()
            self.show(True)
            QTimer.singleShot(0, self.settle)
        elif kind == QEvent.WindowStateChange:
            self.show(True)
        elif kind in (QEvent.Move, QEvent.Resize, QEvent.ActivationChange, QEvent.ZOrderChange) and self.shown:
            self.follow()
        return False

    def show(self, on):
        self.shown = on and self.clear and self.target.isVisible() and not self.target.isMinimized()
        if self.shown:
            self.hwnd = self.hwnd or pane(bool(self.target.windowFlags() & Qt.WindowStaysOnTopHint) or bool(self.target.windowType() == Qt.Popup))
            self.follow()
            win32gui.ShowWindow(self.hwnd, win32con.SW_SHOWNOACTIVATE)
            self.follow()
        elif self.hwnd:
            win32gui.ShowWindow(self.hwnd, win32con.SW_HIDE)

    def settle(self):
        if self.shown:
            self.follow()

    def follow(self):
        above = int(self.target.winId())
        if self.target.windowType() in (Qt.Tool, Qt.Popup) and win32gui.GetWindow(above, win32con.GW_OWNER) != self.hwnd:
            user32.SetWindowLongPtrW(above, -8, self.hwnd)
        left, top, right, bottom = win32gui.GetWindowRect(above)
        ratio = self.target.devicePixelRatioF()
        if self.body:
            inner = self.body()
            left, top, right, bottom = left + round(inner.left() * ratio), top + round(inner.top() * ratio), left + round(inner.right() * ratio), top + round(inner.bottom() * ratio)
        inset = round(((0 if self.body else self.margin) + 1) * ratio)
        size = max(1, right - left - 2 * inset), max(1, bottom - top - 2 * inset)
        if size != self.size:
            round_by = round(2 * (self.radius - 1) * ratio)
            win32gui.SetWindowRgn(self.hwnd, win32gui.CreateRoundRectRgn(0, 0, size[0] + 1, size[1] + 1, round_by, round_by), True)
            self.size = size
        win32gui.SetWindowPos(self.hwnd, above, left + inset, top + inset, *size, FIXED)


def paint_glass(brush, body, radius, colors, clear, energy=0.0, turn=None):
    brush.setRenderHint(QPainter.Antialiasing)
    brush.setPen(Qt.NoPen)
    brush.setBrush(QColor(colors["glass"] if clear else colors["base"]))
    brush.drawRoundedRect(body, radius, radius)
    warm = QRadialGradient(QPointF(body.left() + 26, body.top() + 26), 260 + 160 * energy)
    for spot, strength in ((0, 0.17 + 0.4 * energy), (0.45, 0.06 + 0.16 * energy), (1, 0)):
        tint = QColor(colors["accent"])
        tint.setAlphaF(min(1.0, strength))
        warm.setColorAt(spot, tint)
    brush.setBrush(warm)
    brush.drawRoundedRect(body, radius, radius)
    sheen = QLinearGradient(body.topLeft(), QPointF(body.left(), body.top() + min(body.height(), 56)))
    sheen.setColorAt(0, QColor(colors["sheen"]))
    sheen.setColorAt(1, QColor(255, 255, 255, 0))
    brush.setBrush(sheen)
    brush.drawRoundedRect(body, radius, radius)
    edge = QLinearGradient(body.topLeft(), QPointF(body.left() + min(body.width(), 160) * 0.3, body.bottom()))
    edge.setColorAt(0, QColor(colors["rim"]))
    edge.setColorAt(0.4, QColor(colors["line"]))
    edge.setColorAt(1, QColor(colors["glow"]))
    brush.setBrush(Qt.NoBrush)
    brush.setPen(QPen(edge, 1))
    brush.drawRoundedRect(body.adjusted(0.5, 0.5, -0.5, -0.5), radius - 0.5, radius - 0.5)
    if turn is not None:
        light = QConicalGradient(body.center(), -turn * 360)
        for spot, strength in ((0, 1), (0.1, 0.55), (0.28, 0), (0.5, 0), (0.6, 0.5), (0.68, 0), (0.98, 0), (1, 1)):
            tint = QColor(colors["bright"])
            tint.setAlphaF(strength)
            light.setColorAt(spot, tint)
        brush.setPen(QPen(light, 1.8))
        brush.drawRoundedRect(body.adjusted(0.9, 0.9, -0.9, -0.9), radius - 0.9, radius - 0.9)


@lru_cache(8)
def shadow_patch(radius, reach):
    side = 2 * (radius + reach) + 2
    shape = Image.new("L", (side, side))
    ImageDraw.Draw(shape).rounded_rectangle((reach, reach, side - reach - 1, side - reach - 1), radius, fill=255)
    soft = ImageChops.add(shape.filter(ImageFilter.GaussianBlur(reach / 2.6)).point(lambda v: v * 0.3), shape.filter(ImageFilter.GaussianBlur(2.5)).point(lambda v: v * 0.16))
    fade = Image.new("L", (side, side))
    ImageDraw.Draw(fade).rounded_rectangle((3, 3, side - 4, side - 4), radius + reach, fill=255)
    soft = ImageChops.multiply(soft, fade.filter(ImageFilter.GaussianBlur(3)))
    whole = Image.merge("RGBA", (*[Image.new("L", (side, side))] * 3, soft))
    return QPixmap.fromImage(QImage(whole.tobytes(), side, side, side * 4, QImage.Format_RGBA8888).copy())


def paint_shadow(brush, body, radius, reach):
    patch, corner, drop = shadow_patch(round(radius), reach), round(radius) + reach, 3
    side = patch.width()
    outer = body.adjusted(-reach, -reach + drop, reach, reach + drop)
    across = (outer.left(), outer.left() + corner, outer.right() - corner, outer.right())
    down = (outer.top(), outer.top() + corner, outer.bottom() - corner, outer.bottom())
    cuts = (0, corner, side - corner, side)
    for column in range(3):
        for line in range(3):
            if column == line == 1:
                continue
            place = QRectF(QPointF(across[column], down[line]), QPointF(across[column + 1], down[line + 1]))
            brush.drawPixmap(place, patch, QRectF(cuts[column], cuts[line], cuts[column + 1] - cuts[column], cuts[line + 1] - cuts[line]))


def paint_panel(widget, body, radius, reach, energy=0.0, turn=None):
    brush = QPainter(widget)
    paint_shadow(brush, body, radius, reach)
    brush.setRenderHint(QPainter.Antialiasing)
    brush.setPen(Qt.NoPen)
    brush.setCompositionMode(QPainter.CompositionMode_Clear)
    brush.setBrush(Qt.black)
    brush.drawRoundedRect(body, radius, radius)
    brush.setCompositionMode(QPainter.CompositionMode_SourceOver)
    paint_glass(brush, body, radius, widget.colors, widget.glass.clear, energy, turn)
