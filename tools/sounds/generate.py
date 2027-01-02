"""Generates the demo's looping ambient sounds as FLAC files.

Lossy formats change the ends of a file, which would click at every loop.

Usage: python3 tools/sounds/generate.py crates/demo/assets/sounds [NAME...]
Needs NumPy and ffmpeg.
"""
import subprocess
import sys
from pathlib import Path

import numpy as np

import dream_garden
from loops import N, RATE, T, cycles, noise, place, swell, tone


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


# Random seed and loudness of each file, as RMS dBFS. A new seed changes the
# sound. Quiet sounds are quiet at any distance.
SOUNDS = {reactor: (0, -17), turbine: (1, -20), bubbles: (2, -20),
          cargo: (3, -19), console: (4, -26), ventilation: (5, -36),
          **dream_garden.SOUNDS}


def main():
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    for make, (seed, level) in SOUNDS.items():
        if sys.argv[2:] and make.__name__ not in sys.argv[2:]:
            continue
        x = make(np.random.default_rng(seed))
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
