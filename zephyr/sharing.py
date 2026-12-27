import ctypes
import threading
from ctypes import wintypes

user32 = ctypes.WinDLL("user32")
kernel32 = ctypes.WinDLL("kernel32")
HOOK = ctypes.WINFUNCTYPE(ctypes.c_ssize_t, ctypes.c_int, wintypes.WPARAM, wintypes.LPARAM)
user32.SetWindowsHookExW.argtypes, user32.SetWindowsHookExW.restype = [ctypes.c_int, HOOK, wintypes.HINSTANCE, wintypes.DWORD], wintypes.HHOOK
user32.CallNextHookEx.argtypes, user32.CallNextHookEx.restype = [wintypes.HHOOK, ctypes.c_int, wintypes.WPARAM, wintypes.LPARAM], ctypes.c_ssize_t
user32.UnhookWindowsHookEx.argtypes = [wintypes.HHOOK]
kernel32.GetModuleHandleW.argtypes, kernel32.GetModuleHandleW.restype = [wintypes.LPCWSTR], wintypes.HMODULE
INJECTED, EXTENDED, RELEASED = 0x10, 0x01, 0x80


class KeyInput(ctypes.Structure):
    _fields_ = [("vk", wintypes.WORD), ("scan", wintypes.WORD), ("flags", wintypes.DWORD), ("time", wintypes.DWORD), ("extra", ctypes.c_size_t)]


class Input(ctypes.Structure):
    class Body(ctypes.Union):
        _fields_ = [("key", KeyInput), ("pad", ctypes.c_byte * 32)]

    _fields_ = [("type", wintypes.DWORD), ("body", Body)]


class Pressed(ctypes.Structure):
    _fields_ = [("vk", wintypes.DWORD), ("scan", wintypes.DWORD), ("flags", wintypes.DWORD), ("time", wintypes.DWORD), ("extra", ctypes.c_size_t)]


def key_event(vk, scan, flags):
    event = Input(type=1)
    event.body.key = KeyInput(vk, scan, flags, 0, 0)
    return event


def send(events):
    if events:
        user32.SendInput(len(events), (Input * len(events))(*events), ctypes.sizeof(Input))


class KeysHeld:
    def __enter__(self):
        self.kept, self.ready, self.over = [], threading.Event(), threading.Event()
        self.thread = threading.Thread(target=self.watch, daemon=True)
        self.thread.start()
        self.ready.wait(0.5)
        return self

    def __exit__(self, *_):
        self.over.set()
        self.thread.join(1)
        send([key_event(vk, scan, (1 if flags & EXTENDED else 0) | (2 if flags & RELEASED else 0)) for vk, scan, flags in self.kept])

    def watch(self):
        def on_key(code, wparam, lparam):
            if code == 0:
                key = Pressed.from_address(lparam)
                if not key.flags & INJECTED:
                    self.kept.append((key.vk, key.scan, key.flags))
                    return 1
            return user32.CallNextHookEx(None, code, wparam, lparam)

        call = HOOK(on_key)
        hook = user32.SetWindowsHookExW(13, call, kernel32.GetModuleHandleW(None), 0)
        self.ready.set()
        message = wintypes.MSG()
        while not self.over.is_set():
            user32.MsgWaitForMultipleObjects(0, None, False, 5, 0x04FF)
            while user32.PeekMessageW(ctypes.byref(message), None, 0, 0, 1):
                pass
        if hook:
            user32.UnhookWindowsHookEx(hook)
