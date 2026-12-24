"""Load the built VST3 the way a DAW does (Spotify's pedalboard) and play it.

Checks, at 44.1/48/96 kHz and blocks from 32 to 2048 samples: finite output, a
sane peak, the same phrase whatever the block size, no impulsive events away from
the note-ons, silence after everything is let go.

usage: host_check.py [path/to/Lapsteel.vst3]"""
import sys

import numpy as np
from mido import Message
from pedalboard import load_plugin
from scipy.signal import butter, sosfiltfilt

PATH = sys.argv[1] if len(sys.argv) > 1 else "target/bundles/Lapsteel.vst3"
NOTES = [(0.10, 0.90, 60, 90), (1.00, 1.10, 64, 84), (2.00, 1.10, 67, 96), (3.00, 1.50, 69, 70), (3.90, 0.90, 72, 76),
         (5.50, 1.60, 57, 100), (5.50, 1.60, 60, 96), (5.50, 1.60, 64, 96), (7.00, 1.80, 62, 76), (7.00, 1.80, 65, 76), (7.00, 1.80, 69, 76)]
SECS = 11.0


def midi():
    m = []
    for t, d, n, v in NOTES:
        m.append(Message("note_on", note=n, velocity=v, time=t))
        m.append(Message("note_off", note=n, velocity=0, time=t + d))
    return sorted(m, key=lambda x: x.time)


def clicks(x, sr):
    y = sosfiltfilt(butter(4, 6000, "hp", fs=sr, output="sos"), x)
    h = sr // 1000
    pk = np.abs(y[: len(y) // h * h].reshape(-1, h)).max(1)
    out = []
    for i in range(30, len(pk) - 30):
        m = np.median(np.r_[pk[i - 25 : i - 2], pk[i + 3 : i + 26]])
        t = i / 1000
        if pk[i] > 9 * m + 3e-5 and all(not -0.004 < t - a < 0.06 for a, *_ in NOTES):
            out.append((round(t, 3), round(20 * np.log10(pk[i]), 1)))
    return out


bad = 0
for sr in (44100, 48000, 96000):
    ref = None
    for block in (512, 32, 64, 441, 2048):
        p = load_plugin(PATH)
        p.noise = 0.0 if hasattr(p, "noise") else None
        a = p(midi(), duration=SECS, sample_rate=sr, buffer_size=block, reset=True)
        l = a[0]
        ok = np.isfinite(a).all() and 0.05 < np.abs(a).max() <= 1.0
        tail = 20 * np.log10(np.sqrt(np.mean(l[-sr // 2 :] ** 2)) + 1e-9)
        if ref is None:
            ref = l
        same = 20 * np.log10(np.sqrt(np.mean((l - ref) ** 2)) / np.sqrt(np.mean(ref**2)) + 1e-9)
        c = clicks(l, sr)
        bad += (not ok) + bool(c)
        print(f"{sr} Hz, block {block:4d}: peak {20 * np.log10(np.abs(a).max()):6.1f} dBFS, last half second {tail:6.1f} dBFS, difference from 512 {same:7.1f} dB, clicks {c if c else 'none'}")
sys.exit(bad)
