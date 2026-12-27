import threading

import numpy as np

import store

RATE, WIDTH, HOP, LONGEST, KEPT = 16000, 1024, 320, 8, 2000
writing = threading.Lock()


def measure(audio):
    audio = np.asarray(audio, np.float32)[-RATE * LONGEST:]
    if len(audio) < WIDTH * 4:
        return None
    pieces = np.lib.stride_tricks.sliding_window_view(audio, WIDTH)[::HOP] * np.hanning(WIDTH).astype(np.float32)
    power = np.abs(np.fft.rfft(pieces, 2 * WIDTH)) ** 2
    echo = np.fft.irfft(power)[:, :WIDTH]
    loud = np.log(echo[:, 0] + 1e-9)
    lags = echo[:, 40:260] / (echo[:, :1] + 1e-9)
    speaking = loud > np.percentile(loud, 95) - 5
    voiced = speaking & (lags.max(1) > 0.45)
    if voiced.sum() < 5:
        return None
    pitch = 12 * np.log2(RATE / (lags.argmax(1)[voiced] + 40) / 100)
    heights = np.fft.rfftfreq(2 * WIDTH, 1 / RATE)
    bright = np.log(power[:, (heights > 1000) & (heights < 4000)].sum(1) + 1e-9) - np.log(power[:, heights < 1000].sum(1) + 1e-9)
    found = (loud[speaking].mean(), loud[speaking].std(), np.median(pitch), np.percentile(pitch, 90) - np.percentile(pitch, 10), pitch[-5:].mean() - pitch.mean(), bright[voiced].mean(), voiced.sum() / speaking.sum(), speaking.mean(), len(audio) / RATE)
    return [round(float(value), 3) for value in found]


def note(numbers, for_me):
    if numbers:
        with writing:
            rows = store.read_json(store.TONE).get("rows", [])
            store.write_json(store.TONE, {"rows": [*rows, [int(for_me), *numbers]][-KEPT:]})
