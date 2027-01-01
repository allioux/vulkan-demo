"""Dreamlike sounds for Dream Garden, in the spirit of early synthesizers.

Everything pitched uses notes of D major without G, so that the sounds of
neighbouring areas blend. Run `generate.py` to write the files.
"""
import numpy as np

from loops import N, RATE, SECONDS, T, cycles, noise, place, swell, tone

D = 146.83  # D3
E, FS, A, B, CS = (D * 2 ** (n / 12) for n in (2, 4, 7, 9, 11))


def echo(x, rng, seconds=2.5, wet=.5, dark=2500):
    """Large soft room. The convolution wraps around, so the loop stays intact."""
    t = np.arange(N) / RATE
    room = rng.normal(size=N) * np.exp(-6.9 * t / seconds)
    room *= np.minimum(1, t * 60)
    f = np.fft.rfftfreq(N, 1 / RATE)
    gain = np.fft.rfft(room) / np.sqrt(1 + (f / dark) ** 4)
    out = np.fft.irfft(np.fft.rfft(x) * gain, N)
    return x * (1 - wet) + out * wet * x.std() / max(out.std(), 1e-9)


def note(hz, length, attack, decay, partials=((1, 1),)):
    t = np.arange(int(RATE * length)) / RATE
    envelope = np.minimum(1, t / attack) ** 2 * np.exp(-t / decay)
    envelope *= np.minimum(1, (length - t) / (.25 * length))
    return envelope * sum(a * np.exp(-t * (k - 1) * .6)
                          * np.sin(2 * np.pi * hz * k * t)
                          for k, a in partials)


def voice(hz, formants, rate, depth=.9, phase=0.0):
    """Sung vowel: harmonics shaped by the resonances of a throat."""
    bend = depth * np.sin(2 * np.pi * (cycles(rate) * T + phase))
    out = np.zeros(N)
    for k in range(1, int(4200 / hz)):
        f = hz * k
        loud = sum(a * np.exp(-((f - c) / w) ** 2) for c, w, a in formants)
        loud += .03 / k
        if loud > .002:
            out += loud / k ** .5 * np.sin(
                k * (2 * np.pi * cycles(hz) * T + bend * hz / 400) + phase * k)
    return out


def night(rng):
    """Cool air above a distant open chord."""
    out = .8 * noise(rng, 90, 900, 1.6) * swell(.125, .5)
    out += .25 * noise(rng, 1500, 4000, 1) * swell(.1875, .2, .3)
    for hz, slow, phase in ((D / 2, .0625, 0), (A / 2, .125, .3),
                            (D, .0625, .5), (E, .125, .8), (A, .1875, .1)):
        out += .22 * (tone(hz) + tone(hz + .1875)) * swell(slow, .05, phase)
    return out


def crickets(rng):
    """Glassy insects, each with its own pitch and patience."""
    out = np.zeros(N)
    for _ in range(7):
        hz, loud = rng.uniform(2900, 4700), rng.uniform(.25, 1)
        beat, start = rng.integers(14, 30), rng.random()
        for i in range(beat):
            if rng.random() < .18:
                continue
            at = (start + (i + rng.uniform(-.05, .05)) / beat) * N
            for pulse in range(rng.integers(3, 6)):
                t = np.arange(int(RATE * .024)) / RATE
                chirp = np.sin(np.pi * t / .024) ** 2 * np.sin(
                    2 * np.pi * (hz + 900 * t) * t)
                place(out, loud * chirp, int(at + pulse * .034 * RATE))
    return echo(out, rng, .8, .25, 5000) + .02 * noise(rng, 300, 2000)


def pool(rng):
    """Slow water; now and then a drop rings like a small bell."""
    out = .30 * noise(rng, 250, 1400, .8) * swell(.3125, .55)
    out += .16 * noise(rng, 1200, 4200, .6) * swell(.4375, .3, .4)
    for _ in range(150):
        t = np.arange(int(RATE * rng.uniform(.03, .10))) / RATE
        hz = np.exp(rng.uniform(np.log(350), np.log(1500)))
        drop = np.sin(2 * np.pi * hz * (t + 2.2 * t * t)) * np.exp(-t * 45)
        place(out, rng.uniform(.1, .7) * drop * np.minimum(1, t * 600)
              * np.minimum(1, (t[-1] - t) * 300), rng.integers(N))
    bells = np.zeros(N)
    for _ in range(13):
        hz = rng.choice([D, E, FS, A, B]) * rng.choice([4, 4, 8])
        place(bells, rng.uniform(.3, .9) * note(
            hz, 2.2, .004, .5, ((1, 1), (2.76, .25), (5.4, .08))),
            rng.integers(N))
    return out + echo(bells, rng, 2.5, .6) * 1.1


def choir(rng):
    """The great coral head hums to itself."""
    hum = ((300, 130, 1), (760, 160, .30), (2300, 300, .03))
    ah = ((600, 160, 1), (1050, 180, .55), (2500, 350, .06))
    out = np.zeros(N)
    for hz, vowel, slow, phase, loud in (
            (D / 2, hum, .0625, .0, 1.0), (A / 2, hum, .0625, .2, .8),
            (D, hum, .125, .1, .8), (FS, ah, .0625, .55, .5),
            (A, ah, .125, .6, .45), (CS, ah, .0625, .8, .30),
            (E * 2, ah, .0625, .35, .20)):
        part = sum(voice(hz * (1 + d), vowel, rng.uniform(4.4, 5.6), .9,
                         rng.random()) for d in (-.0035, 0, .004))
        out += loud * part / part.std() * swell(slow, .04, phase) ** 1.5
    return echo(out, rng, 4, .6, 1800)


def breaths(rng, count, rattle):
    """Breathing in and out through a very large nose."""
    out = np.zeros(N)
    u = (T * count / SECONDS) % 1
    into = np.sin(np.pi * np.clip(u / .42, 0, 1)) ** 2
    from_ = np.sin(np.pi * np.clip((u - .48) / .50, 0, 1)) ** 1.5
    out += into * (noise(rng, 260, 1100, .8) * .5
                   + noise(rng, 900, 2600, .6) * .18)
    out += from_ * noise(rng, 130, 700, 1.2) * .7
    flutter = np.sin(2 * np.pi * (cycles(rattle) * T + .8 * tone(.25)))
    snore = sum(noise(rng, c - w, c + w, .4) * a for c, w, a in (
        (150, 40, 1), (420, 90, .6), (900, 160, .2)))
    return out, into, from_, np.clip(flutter, 0, 1) ** 3 * snore


def snore(rng):
    """The drowsy pink head, ending each breath on a small whistle."""
    out, into, from_, rough = breaths(rng, 3, 23)
    out += into * rough * 1.1
    glide = 2 * np.pi * (cycles(740) * T + 5 * np.sin(
        2 * np.pi * T * 3 / SECONDS) * 3)
    out += .10 * from_ ** 3 * np.sin(glide)
    return echo(out, rng, 1.6, .35, 2200)


def murmur(rng):
    """The furious lilac head mutters words nobody can make out."""
    out, _, from_, rough = breaths(rng, 2, 31)
    out = .5 * out + rough * from_ * .8
    talk = np.zeros(N)
    vowels = ((300, 870), (400, 1700), (640, 1190), (450, 1000), (560, 1500))
    at = .6
    while at < SECONDS - 1.2:
        size = rng.uniform(.14, .34)
        t = np.arange(int(RATE * size)) / RATE
        hz = rng.uniform(62, 84) * (1 + rng.uniform(-.12, .08) * t / size)
        first, second = vowels[rng.integers(len(vowels))]
        phase = 2 * np.pi * np.cumsum(hz) / RATE
        word = sum((np.exp(-((72 * k - first) / 110) ** 2)
                    + .5 * np.exp(-((72 * k - second) / 170) ** 2) + .03)
                   * np.sin(k * phase) for k in range(1, 34))
        place(talk, word * np.sin(np.pi * t / size) ** .8
              * rng.uniform(.5, 1), int(at * RATE))
        at += size * rng.uniform(.8, 1.15) + (
            rng.uniform(.5, 1.3) if rng.random() < .22 else 0)
    return echo(out + talk * .55, rng, 2.2, .55, 1500)


def theremin(rng):
    """A lonely tune that slides between its notes."""
    tune = ((A, 2.2), (FS * 2, 2.6), (E * 2, 1.2), (D * 2, 2.4), (B, 1.4),
            (A, 2.8), (None, 3.4))
    hz, loud = np.zeros(N), np.zeros(N)
    at, last = 0, A
    for pitch, seconds in tune:
        end = min(at + int(seconds * RATE), N)
        hz[at:end] = pitch or A
        loud[at:end] = pitch is not None
        at = end
    hz[at:], loud[at:] = A, 0

    def smooth(x, seconds):
        f = np.fft.rfftfreq(N, 1 / RATE)
        return np.fft.irfft(np.fft.rfft(x) * np.exp(-(f * seconds) ** 2), N)

    hz = np.exp(smooth(np.log(hz), .45))
    loud = np.clip(smooth(loud, .8), 0, 1) ** 1.5
    hz *= 1 + .011 * tone(5.25) * swell(.3125, .3)
    turns = np.cumsum(hz) / RATE
    turns *= round(turns[-1]) / turns[-1]  # Ends on a whole cycle.
    out = loud * sum(a * np.sin(2 * np.pi * k * turns)
                     for k, a in ((1, 1), (2, .34), (3, .16), (4, .05)))
    return echo(out, rng, 4.5, .62, 2200)


def glass(rng):
    """Wet fingers on the rims of glasses, one chord after another."""
    out = np.zeros(N)
    chords = ((D, A, E * 2, FS * 2), (B, FS, D * 2, CS * 2),
              (A, E, CS * 2, E * 2), (E, B, D * 2, A * 2))
    for i, chord in enumerate(chords):
        for j, hz in enumerate(chord):
            start = (i * SECONDS / 4 + j * .55 + rng.uniform(0, .25)) * RATE
            for d in (-.9, .9):  # Two rims beat against each other.
                place(out, note(hz * 2 + d, 6.5, 1.3, 2.4,
                                ((1, 1), (2, .16), (3.01, .05)))
                      * rng.uniform(.5, 1), int(start))
    return echo(out, rng, 4.5, .5, 3500)


def organ(rng):
    """Warm lounge organ through a turning speaker, with a sleepy vibraphone."""
    bars = ((.5, .5), (1, 1), (1.5, .25), (2, .5), (3, .28), (4, .16), (6, .06))
    first = (D, FS, A, CS * 2)
    second = (B / 2, FS, A, D * 2)
    mix = .5 + .5 * np.tanh(3 * tone(1 / SECONDS))
    spin = tone(.875) / (2 * np.pi)
    out = np.zeros(N)
    for chord, loud in ((first, mix), (second, 1 - mix)):
        for hz in chord:
            out += loud * sum(
                a * np.sin(2 * np.pi * cycles(hz * k) * T + spin * k * 1.6)
                for k, a in bars)
    out *= .78 + .22 * tone(.875, .2)
    vibes = np.zeros(N)
    for i in range(12):
        hz = rng.choice([D, E, FS, A, B, CS]) * rng.choice([2, 4])
        place(vibes, note(hz, 3.2, .006, 1.0, ((1, 1), (4, .12)))
              * (1 + .35 * np.sin(2 * np.pi * 4.5 * np.arange(
                  int(RATE * 3.2)) / RATE)),
              int((i + rng.choice([0, .5])) * N / 12))
    return echo(out / out.std() + .8 * vibes / vibes.std(), rng, 2.2, .35,
                2600)


def spiral(rng):
    """A tone that climbs forever without getting higher, like the ramp."""
    out = np.zeros(N)
    log2 = np.log(2)
    for ratio, loud in ((1, 1), (1.5, .55)):
        start = rng.random() * 2 * np.pi
        for k in range(9):
            low = 27.5 * ratio * 2 ** k
            # An octave per loop: each voice ends where the next one began.
            phase = start + 2 * np.pi * low * SECONDS / log2 * (
                2 ** (T / SECONDS) - 1)
            start += 2 * np.pi * low * SECONDS / log2
            octave = np.log2(low / 220) + T / SECONDS
            out += loud * np.exp(-(octave / 1.5) ** 2) * np.sin(phase)
    out *= swell(.25, .7)
    air = noise(rng, 150, 800, 1) * swell(.125, .2)
    return echo(out / out.std() + .35 * air, rng, 5, .55, 2000)


# Loudness of each file, as RMS dBFS.
SOUNDS = {night: -36, crickets: -33, pool: -27, choir: -23, snore: -25,
          murmur: -24, theremin: -25, glass: -25, organ: -26, spiral: -25}
