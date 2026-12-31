"""Generates the viewer's looping ambient sounds as FLAC files.

Lossy formats change the ends of a file, which would click at every loop.

Usage: python3 tools/sounds/generate.py crates/viewer/assets/sounds
Needs NumPy and ffmpeg.
"""
import subprocess
import sys
from pathlib import Path

import numpy as np

RATE = 22050  # Nothing here is above 6 kHz.
SECONDS = 16
N = RATE * SECONDS
T = np.arange(N) / RATE


def cycles(hz):
    """Rounds a frequency so that a whole number of cycles fits in the loop."""
    return round(hz * SECONDS) / SECONDS


def tone(hz, phase=0.0):
    return np.sin(2 * np.pi * (cycles(hz) * T + phase))


def swell(hz, low, phase=0.0):
    """A slow volume change between `low` and 1."""
    return low + (1 - low) * (.5 + .5 * tone(hz, phase))


def noise(rng, low, high, slope=1.0):
    """Noise between two frequencies. It is built from its spectrum, so it loops."""
    f = np.fft.rfftfreq(N, 1 / RATE)
    f[0] = 1
    gain = f ** (-slope / 2)
    gain /= np.sqrt(1 + (low / f) ** 8) * np.sqrt(1 + (f / high) ** 8)
    gain[0] = 0
    out = np.fft.irfft(gain * np.exp(2j * np.pi * rng.random(len(f))), N)
    return out / out.std()


def place(out, sound, start):
    """Adds a short sound, wrapping around the end of the loop."""
    np.add.at(out, (start + np.arange(len(sound))) % N, sound)


def reactor(rng):
    out = sum(a * (tone(f) + .7 * tone(f + d)) for f, d, a in (
        (45, .25, 1.0), (90, .375, .7), (135, .5, .4), (180, .25, .3),
        (270, .625, .16), (405, .5, .08)))
    return out * swell(.5, .45) + .35 * noise(rng, 40, 500) * swell(.25, .5, .3)


def turbine(rng):
    wobble = 1.5 * tone(.375) / (2 * np.pi)
    whine = sum(a * np.sin(2 * np.pi * (cycles(f) * T + k * wobble))
                for k, f, a in ((1, 165, .8), (2, 330, .5), (3, 495, .22),
                                (5, 825, .1), (8, 1320, .05)))
    return whine + .8 * noise(rng, 250, 1800, .6) * swell(5.5, .75)


def bubbles(rng):
    out = .25 * noise(rng, 120, 900)
    for _ in range(260):
        length = int(RATE * rng.uniform(.04, .16))
        t = np.arange(length) / RATE
        base = np.exp(rng.uniform(np.log(180), np.log(900)))
        phase = 2 * np.pi * base * (t + rng.uniform(1, 3) * t * t)
        decay = np.exp(-t * rng.uniform(25, 60)) * np.minimum(1, t * 400)
        fade = np.minimum(1, (length - np.arange(length)) / 200)
        place(out, rng.uniform(.3, 1.6) * np.sin(phase) * decay * fade,
              rng.integers(N))
    return out


def cargo(rng):
    out = noise(rng, 35, 160, 1.5) * swell(.125, .5)
    out += .3 * noise(rng, 200, 900, 1.2) * swell(.1875, .3, .4)
    for _ in range(5):  # Distant metal under strain.
        length = int(RATE * rng.uniform(1.2, 2.6))
        t = np.arange(length) / RATE
        base = rng.uniform(70, 150)
        bend = 1 + rng.uniform(-.06, .06) * t
        ring = sum(a * np.sin(2 * np.pi * base * r * bend * t)
                   for r, a in ((1, 1), (2.76, .6), (5.4, .3), (8.93, .12)))
        envelope = np.sin(np.pi * np.arange(length) / length) ** 3
        place(out, rng.uniform(.4, .9) * ring * envelope, rng.integers(N))
    return out


def console(rng):
    out = sum(a * tone(f) for f, a in (
        (100, .6), (200, .5), (400, .25), (800, .12), (1200, .06)))
    return out * swell(1, .8) + .12 * noise(rng, 900, 5000, .5)


def ventilation(rng):
    return noise(rng, 60, 700, 1.4) * swell(.125, .8)


# Loudness of each file, as RMS dBFS. Quiet sounds are quiet at any distance.
SOUNDS = {reactor: -17, turbine: -20, bubbles: -20, cargo: -19, console: -26,
          ventilation: -36}


def main():
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    for index, (make, level) in enumerate(SOUNDS.items()):
        x = make(np.random.default_rng(index))
        x *= 10 ** (level / 20) / x.std()
        peak = np.abs(x).max()
        if peak > .7:  # Leave room for several sounds at once.
            x *= .7 / peak
        path = folder / f"{make.__name__}.flac"
        subprocess.run(
            ["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(RATE),
             "-ac", "1", "-i", "-", "-c:a", "flac", "-sample_fmt", "s16",
             "-compression_level", "12", "-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a",
             "+bitexact", str(path)],
            input=x.astype("<f4").tobytes(), check=True)
        print(f"{path}: rms {20 * np.log10(x.std()):.1f} dB, "
              f"peak {20 * np.log10(np.abs(x).max()):.1f} dB, "
              f"{path.stat().st_size // 1024} KiB")


main()
