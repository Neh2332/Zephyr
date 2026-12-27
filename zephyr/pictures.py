import io
import re
import time
from contextlib import contextmanager

import win32clipboard
import win32gui
from PIL import Image
from PySide6.QtCore import QByteArray, QRectF, Qt
from PySide6.QtGui import QImage, QPainter
from PySide6.QtSvg import QSvgRenderer

SIZE = (1000, 700)
PRIVATE = "ExcludeClipboardContentFromMonitorProcessing"
HANDLES = {2, 3, 9, 14}
SELECT_ALL, PASTE = 0xE12A, 0xE125


def render(svg, size=SIZE):
    svg = re.sub(r"&(?!#?\w+;)", "&amp;", svg)
    if "xmlns=" not in svg:
        svg = svg.replace("<svg", "<svg xmlns='http://www.w3.org/2000/svg'", 1)
    drawing = QSvgRenderer(QByteArray(svg.encode()))
    if not drawing.isValid():
        raise ValueError("That SVG could not be read. Send complete, simpler SVG")
    drawing.setAspectRatioMode(Qt.KeepAspectRatio)
    picture = QImage(*size, QImage.Format_RGB888)
    picture.fill(Qt.white)
    brush = QPainter(picture)
    brush.setRenderHint(QPainter.Antialiasing)
    drawing.render(brush, QRectF(picture.rect()))
    brush.end()
    return Image.frombuffer("RGB", size, bytes(picture.constBits()), "raw", "RGB", picture.bytesPerLine(), 1)


@contextmanager
def clipboard():
    for attempt in range(20):
        try:
            win32clipboard.OpenClipboard()
            break
        except win32clipboard.error:
            if attempt == 19:
                raise RuntimeError("Another app is using the clipboard") from None
            time.sleep(0.02)
    try:
        yield
    finally:
        win32clipboard.CloseClipboard()


def saved():
    kept, number = [], 0
    while number := win32clipboard.EnumClipboardFormats(number):
        if number in HANDLES or 0x80 <= number < 0x400:
            continue
        try:
            kept.append((number, win32clipboard.GetGlobalMemory(win32clipboard.GetClipboardDataHandle(number))))
        except Exception:
            continue
    return kept


@contextmanager
def lent(picture):
    out = io.BytesIO()
    picture.save(out, "BMP")
    with clipboard():
        before = saved()
        win32clipboard.EmptyClipboard()
        win32clipboard.SetClipboardData(win32clipboard.CF_DIB, out.getvalue()[14:])
        win32clipboard.SetClipboardData(win32clipboard.RegisterClipboardFormat(PRIVATE), b"\0\0\0\0")
    ours = win32clipboard.GetClipboardSequenceNumber()
    try:
        yield
    finally:
        with clipboard():
            if win32clipboard.GetClipboardSequenceNumber() == ours:
                win32clipboard.EmptyClipboard()
                for number, data in before:
                    win32clipboard.SetClipboardData(number, data)


def tell(hwnd, command):
    win32gui.SendMessageTimeout(hwnd, 0x111, command, 0, 2, 4000)
