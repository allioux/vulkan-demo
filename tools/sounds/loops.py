"""Building blocks for sounds that loop without a click."""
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
