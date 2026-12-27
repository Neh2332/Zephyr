import ctypes
import time

from PySide6.QtCore import QObject, Qt, QTimer


def lively():
    on = ctypes.c_int(1)
    ctypes.windll.user32.SystemParametersInfoW(0x1042, 0, ctypes.byref(on), 0)
    return bool(on.value)


class Spring:
    def __init__(self, value, stiffness=420.0, damping=34.0):
        self.value = self.goal = float(value)
        self.speed, self.stiffness, self.damping = 0.0, stiffness, damping

    def jump(self, value):
        self.value = self.goal = float(value)
        self.speed = 0.0

    def moving(self):
        return self.value != self.goal

    def step(self, seconds):
        while seconds > 0 and self.moving():
            slice_ = min(seconds, 0.004)
            self.speed += ((self.goal - self.value) * self.stiffness - self.speed * self.damping) * slice_
            self.value += self.speed * slice_
            seconds -= slice_
            if abs(self.goal - self.value) < 0.004 * max(1.0, abs(self.goal)) and abs(self.speed) < 6:
                self.jump(self.goal)
        return self.moving()


class Ease(QObject):
    def __init__(self, owner, changed):
        super().__init__(owner)
        self.springs, self.changed, self.last = {}, changed, 0.0
        self.timer = QTimer(self, interval=7, timerType=Qt.PreciseTimer, timeout=self.tick)

    def spring(self, name, value, stiffness=420.0, damping=34.0):
        self.springs[name] = Spring(value, stiffness, damping)
        return self.springs[name]

    def value(self, name):
        return self.springs[name].value

    def aim(self, name, goal, at_once=False):
        spring = self.springs[name]
        if at_once or not lively():
            spring.jump(goal)
            self.changed()
            return
        spring.goal = float(goal)
        if spring.moving() and not self.timer.isActive():
            self.last = time.monotonic()
            self.timer.start()

    def tick(self):
        now = time.monotonic()
        passed, self.last = min(0.05, now - self.last), now
        if not any([spring.step(passed) for spring in self.springs.values()]):
            self.timer.stop()
        self.changed()
