"""Measurements on lapsteel-render, or on any recording.

  analyze.py tune [key=value …]          tuning of held keys, cents
  analyze.py glide KEY [key=value …]     pitch just after plucks of rising strength
  analyze.py decay FILE T0 T1 [FMAX]     decay of every partial, dB/s
  analyze.py clicks FILE …               impulsive events (6 kHz up, 9 × their surroundings)
  analyze.py spectrum FILE …             long-term spectrum, dB re 250–1000 Hz, and its centroid
  analyze.py presets [SCRIPT]            loudness, peak and speed of every factory preset (needs ffmpeg)

key=value pairs are preset keys (glide=0.9, amp=2, …). Build the renderer first:
  cargo build --release --no-default-features --bin lapsteel-render"""
import glob
import os
import re
import subprocess
import sys
import tempfile

import numpy as np
from scipy.signal import butter, hilbert, sosfiltfilt

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
RENDER = os.path.join(ROOT, "target", "release", "lapsteel-render")
PLAIN = ["vibrato=0", "loose=0", "approach=0", "noise=0", "amp=2", "room=0", "reverb=0"]


def load(fn, sr=48000):
    p = subprocess.run(["ffmpeg", "-v", "error", "-i", fn, "-ac", "1", "-ar", str(sr), "-f", "f32le", "-"], capture_output=True, check=True)
    return np.frombuffer(p.stdout, np.float32).astype(float), sr


def render(script, secs, opts, preset="default"):
    f = tempfile.NamedTemporaryFile(suffix=".wav", delete=False).name
    r = subprocess.run([RENDER, f, preset, script, str(secs), "48000", *opts], capture_output=True, text=True, check=True)
    return f, r.stderr


def tune(opts):
    for key in range(33, 98, 4):
        fn, _ = render(f"n{key}", 3, PLAIN + opts)
        x, sr = load(fn)
        f0 = 440 * 2 ** ((key - 69) / 12)
        out = []
        for t in (0.35, 1.2):
            n, h = int(0.4 * sr), 480
            k, w = np.arange(n), np.hanning(n)
            at = lambda o, f: np.sum(x[int(t * sr) + o : int(t * sr) + o + n] * w * np.exp(-2j * np.pi * f * k / sr))
            f = max(np.arange(0.97 * f0, 1.03 * f0, 0.25), key=lambda f: abs(at(0, f)))
            d = np.angle(at(h, f) / at(0, f) * np.exp(-2j * np.pi * f * h / sr)) / (2 * np.pi * h / sr)
            out.append(1200 * np.log2((f + d) / f0))
        print(f"key {key:3d}: {out[0]:+.2f} cents at 0.35 s, {out[1]:+.2f} at 1.2 s")


def glide(key, opts):
    fn, _ = render(f"d{key}", 5, PLAIN + opts)
    x, sr = load(fn)
    f0 = 440 * 2 ** ((key - 69) / 12)
    y = sosfiltfilt(butter(4, [0.75 * f0, 1.35 * f0], "bp", fs=sr, output="sos"), x)
    fi = np.gradient(np.unwrap(np.angle(hilbert(y)))) * sr / 2 / np.pi
    for k, v in enumerate((0.15, 0.35, 0.55, 0.8, 1.0)):
        t0 = 0.1 + k * 5 / 5.2
        s = x[int((t0 + 0.05) * sr) : int((t0 + 0.45) * sr)]
        c = [1200 * np.log2(np.median(fi[int((t0 + d - 0.01) * sr) : int((t0 + d + 0.01) * sr)]) / f0) for d in (0.03, 0.08, 0.2, 0.6)]
        print(f"velocity {v:.2f}: {10 * np.log10(np.mean(s**2)):6.1f} dB; cents at 30, 80, 200, 600 ms:", " ".join(f"{q:+.1f}" for q in c))


def decay(fn, t0, t1, fmax=5000.0):
    x, sr = load(fn)
    s = x[int(t0 * sr) : int(t1 * sr)]
    n = min(16384, len(s))
    spec = 20 * np.log10(np.abs(np.fft.rfft(s[:n] * np.hanning(n), 4 * n)) + 1e-12)
    fr = np.fft.rfftfreq(4 * n, 1 / sr)
    top = spec.max()
    pk = [i for i in range(8, len(spec) - 8) if spec[i] == spec[i - 8 : i + 9].max() and spec[i] > top - 50 and 60 < fr[i] < fmax]
    k = np.arange(len(s))
    for i in pk:
        z = s * np.exp(-2j * np.pi * fr[i] * k / sr)
        w = np.hanning(int(0.12 * sr))
        env = np.abs(np.convolve(z, w / w.sum(), "same"))[:: sr // 100]
        lv = 20 * np.log10(env + 1e-12)
        t = np.arange(len(lv)) / 100
        ok = (t > 0.09) & (t < t[-1] - 0.09) & (lv > np.percentile(lv, 3) + 10)
        if ok.sum() > 30:
            a, b = np.polyfit(t[ok], lv[ok], 1)
            r = np.std(lv[ok] - a * t[ok] - b)
            print(f"{fr[i]:8.1f} Hz  {spec[i] - top:6.1f} dB  {a:7.1f} dB/s  (scatter {r:.1f} dB)")


def clicks(files):
    for fn in files:
        x, sr = load(fn)
        y = sosfiltfilt(butter(4, 6000, "hp", fs=sr, output="sos"), x)
        h = sr // 1000
        pk = np.abs(y[: len(y) // h * h].reshape(-1, h)).max(1)
        ev = []
        for i in range(12, len(pk) - 12):
            m = np.median(np.r_[pk[max(0, i - 25) : i - 2], pk[i + 3 : i + 26]])
            if pk[i] > 9 * m + 2e-5 and (not ev or i / 1000 - ev[-1][0] > 0.012):
                ev.append((i / 1000, 20 * np.log10(pk[i])))
        print(f"{os.path.basename(fn)}: {len(ev)} events", " ".join(f"{t:.3f}s ({l:.0f} dBFS)" for t, l in ev))


def spectrum(files):
    edges = [80, 125, 200, 315, 500, 800, 1250, 2000, 3150, 5000, 8000, 12500]
    print(" " * 24 + "".join(f"{int(np.sqrt(a * b)):7d}" for a, b in zip(edges, edges[1:])) + "  centroid, Hz")
    for fn in files:
        x, sr = load(fn, 44100)
        n = 8192
        fr = [x[i : i + n] for i in range(0, len(x) - n, n // 2)]
        e = np.array([np.mean(f**2) for f in fr])
        keep = e > 1e-3 * np.percentile(e, 95)
        p = np.mean([np.abs(np.fft.rfft(f * np.hanning(n))) ** 2 for f, q in zip(fr, keep) if q], 0)
        f = np.fft.rfftfreq(n, 1 / sr)
        ref = 10 * np.log10(p[(f >= 250) & (f < 1000)].sum())
        v = [10 * np.log10(p[(f >= a) & (f < b)].sum() + 1e-30) - ref for a, b in zip(edges, edges[1:])]
        print(f"{os.path.basename(fn)[:24]:24s}" + "".join(f"{q:7.1f}" for q in v) + f"  {np.sum(f * p) / p.sum():6.0f}")


def presets(script="phrase"):
    for f in sorted(glob.glob(os.path.join(ROOT, "factory", "*", "*.preset"))):
        fn, err = render(script, 14, [], f)
        log = subprocess.run(["ffmpeg", "-hide_banner", "-i", fn, "-af", "ebur128=peak=true", "-f", "null", "-"], capture_output=True, text=True).stderr
        lufs = float(re.findall(r"I:\s+(-?[\d.]+) LUFS", log)[-1])
        peak = float(re.findall(r"Peak:\s+(-?[\d.]+) dBFS", log)[-1])
        print(f"{f.split(os.sep)[-2]:11s} {os.path.basename(f)[:-7]:18s} {lufs:6.1f} LUFS  peak {peak:6.1f} dBFS  {re.search(r'([\d.]+)x rt', err).group(1)}× real time")
        os.unlink(fn)


if __name__ == "__main__":
    a = sys.argv[1:]
    if not a:
        sys.exit(__doc__)
    cmd, rest = a[0], a[1:]
    if cmd == "tune":
        tune(rest)
    elif cmd == "glide":
        glide(int(rest[0]), rest[1:])
    elif cmd == "decay":
        decay(rest[0], float(rest[1]), float(rest[2]), *(float(q) for q in rest[3:4]))
    elif cmd == "clicks":
        clicks(rest)
    elif cmd == "spectrum":
        spectrum(rest)
    elif cmd == "presets":
        presets(*rest[:1])
    else:
        sys.exit(__doc__)
