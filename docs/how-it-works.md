# How a film becomes text

A language model reads **tokens**: small pieces of text. It does not sit in the room. It has no ears and no eyes of its own. Some assistants accept pictures or sound, but what they can take in, and how much, differs from one to the next. Text goes into every one of them. So this tool turns what happens in a film into lines of text, each with its time.

This page follows one event the whole way: a key lands on a table and rings. The key is a small grey square and the table a brown bar, drawn by [`key.py`](key.py), so you can make the same film and check every number here:

```sh
python docs/key.py
audience key.mp4 --all
```

It needs ffmpeg, Python and the tool. The film is 3 seconds long, 640x360, 30 pictures a second. The key falls, touches the table at 1.00 s, and from that moment the sound is two tones (1760 and 4310) and a very short burst of noise.

## 1. The air moves

When the key hits the table, both shake. The shaking pushes the air next to them, that air pushes the air next to it, and a wave of higher and lower pressure travels across the room. Your eardrum follows it in and out. A microphone has a thin skin that does the same, and turns the movement into a changing voltage.

## 2. The samples

A computer cannot keep a smooth movement. It measures the voltage again and again at equal steps, and keeps the numbers. Films often carry 48,000 of them a second. Each number is one **sample**.

The tool asks ffmpeg for the sound at 22,050 samples a second (`src/ears/mod.rs`), which holds everything up to about 11,000 rounds a second. Here are 111 samples of the ringing:

![A wavy line through 111 dots: one round of the 1760 tone is about 12.5 dots long, and a faster, smaller wobble from the 4310 tone rides on top of it](wave.svg)

## 3. What a frequency is

If the pattern comes back again and again, how many times it comes back in one second is its **frequency**, in **hertz** (Hz). 440 Hz is 440 rounds a second, the A that orchestras often tune to. More rounds a second sound higher. Twice the frequency sounds like the same note one **octave** up: 440 is A4, 880 is A5, 1760 is A6.

A real sound is many frequencies at once. The wave above shows two: the big rounds, and the small fast wobble on top.

## 4. Finding the frequency: slide the wave over itself

The tool uses **YIN** (`src/ears/pitch.rs`). The idea: take a piece of the wave, make a copy, slide the copy to the right one sample at a time, and at each step ask how different the two are. When the copy has moved by exactly one round, it lies on top of itself and the difference falls to almost nothing.

You can do it by hand. Take this wave, which comes back every 4 samples:

```
0  3  0  -3  0  3  0  -3
```

Compare the first four numbers with the four that start `t` places later. Subtract each pair, square it, add them up.

| slide `t` | compared with | difference | difference, made fair |
|---|---|---|---|
| 1 | 3 0 -3 0 | 9+9+9+9 = 36 | 36 x 1 / 36 = 1.00 |
| 2 | 0 -3 0 3 | 0+36+0+36 = 72 | 72 x 2 / 108 = 1.33 |
| 3 | -3 0 3 0 | 9+9+9+9 = 36 | 36 x 3 / 144 = 0.75 |
| 4 | 0 3 0 -3 | 0+0+0+0 = 0 | 0 x 4 / 144 = **0.00** |

"Made fair" means: times `t`, divided by all the differences so far added up. It stops very small slides from winning only because the wave has had no time to change. The first slide where this number drops low is one round: 4 samples. If the samples came 4,000 a second, that would be 4,000 / 4 = 1000 Hz.

The same on the key, 0.02 s after it lands, with 1,024 samples in place of four:

| slide | difference, made fair |
|---|---|
| 11 | 0.253 |
| **12** | **0.111** |
| 13 | 0.133 |
| 25 | 0.013 |

The first slide below the tool's limit of 0.15 is 12. The true low place lies between 12 and 13, and drawing a smooth curve through the three points puts it at 12.37 samples. 22,050 / 12.37 = 1783 Hz. A moment later the fast wobble has faded and the answer settles: the timeline reads `a held note, A6 for 0.7 s (1762 Hz)`. What was put in was 1760.

Look at slide 25. It fits even better, because it is two whole rounds. A wave that fits after one round also fits after two, and two rounds would be read as half the frequency, one octave too low. That is why the tool takes the **first** good dip and not the best one.

For high notes the rounds are only a few samples long, and this method slips. From about 1,900 Hz up, the tool reads the frequency from the spectrum instead: it splits the sound into its frequencies (a Fourier transform) and takes the strongest one, when one clearly stands out. A struck thing gets the same treatment, which gives the `main tone 1760 Hz (A6)` in its line. It says this only from 200 Hz up and when one tone holds at least half of the energy, so that a thud or a burst of noise is not given a false note.

## 5. How loud, and why decibels

Ears do not count loudness in equal steps. From a whisper to a shout the power in the air grows many thousands of times. So loudness is written in **decibels**, where every step of 10 means ten times the power. Twenty more is a hundred times.

For a whole film the tool follows **ITU-R BS.1770**, the method broadcasters use: it weighs the frequencies roughly the way ears do and leaves very quiet stretches out of the average. The result is in LUFS. Ours reads `-15.2 LUFS`.

A **hit** is found where new frequencies appear suddenly. The line says how far the sound stepped up (`rises 20 dB`), how long it took to fade (`dies in 0.33 s`) and where the middle of its energy lies (`centre 1885 Hz`).

## 6. Light

A picture is a grid of dots called **pixels**, each three numbers: red, green and blue. A film is many pictures, **frames**, shown fast enough that we see movement. Nothing in a frame says "a thing moved". That has to be worked out from two frames.

The tool shrinks each frame so that its longer side is 160 pixels, and makes a grey copy (`src/eyes/watch.rs`). It cuts the picture into small patches. For each patch of one frame it looks around in the next for the place that differs least (`src/eyes/flow.rs`), first roughly on a half-size copy, then exactly. That gives an arrow per patch. If most arrows agree, the camera moved. The patches that move in their own way belong to things, and the tool follows them from frame to frame.

For our key that becomes:

```
0:00.27 to 0:01.00   see   move      something grey (5% of the picture): top to bottom, down by 37% of the long side; starts softly, stops hard or leaves at speed
```

## 7. One clock for both

Pictures and sound are counted from the same start: a frame by its number and the frames per second, a sample by its number and the samples per second. Both become seconds, and seconds can be compared.

![Two rows on one line of time. See: something falls until 1 second, then nothing moves. Hear: silence until 1 second, then a hit, then a held note](clock.svg)

This is the part neither sense has alone: the fall ends at 1.00 s and the hit begins at 1.00 s.

## 8. The line the model gets

Here is all of it, exactly as the tool wrote it:

```
0:00.00 to 0:03.02   hear  loudness  the sound is loud overall (-15.2 LUFS)
0:00.00 to 0:01.00   hear  silence   complete silence (digital zero) for 1.0 s
0:00.10 to 0:00.37   see   tiny      only something tiny or faint changes: top, 53% across and 13% down
0:00.27 to 0:01.00   see   move      something grey (5% of the picture): top to bottom, down by 37% of the long side; starts softly, stops hard or leaves at speed
0:01.00              see   change    something appears: bottom, 15% wide and 9% high
0:01.00              hear  hit       a sudden sound (rises 20 dB, dies in 0.33 s, centre 1885 Hz, main tone 1760 Hz (A6))
0:01.02 to 0:01.74   hear  melody    a held note, A6 for 0.7 s (1762 Hz)
0:01.03 to 0:02.97   see   hold      nothing moves for 1.9 seconds
0:01.73 to 0:03.02   hear  silence   near silence (only faint noise) for 1.3 s
```

Nine lines for three seconds. A model can now answer "what happens when the thing lands?" and point at the second.

## What is lost on the way

* **Names.** The tool does not know it is a key or a table. It says "something grey". The pictures it writes can show a model or a person what the thing looks like; the text alone cannot.
* **Detail.** Pictures are shrunk to 160 pixels and colours are named roughly. Very small or faint things become `tiny`, or are missed.
* **Most of the sound.** The 4310 tone and the burst of noise are not in any line. One main tone is reported, not the whole colour of a sound, so two different objects ringing the same note read much alike.
* **Some of the reading is off.** The "change" line reports something appearing where the key comes to rest, which is the same square and not a new thing. The first pitch reading above was 1783, not 1760.
* **Meaning.** Words need whisper.cpp. Tone of voice, a face, whether a moment is funny: not measured.

So a timeline is a set of measurements with times on it, not the film. When it matters, look at the pictures, or at the film.

## Where the methods come from

YIN is by de Cheveigné and Kawahara (2002). Loudness follows ITU-R BS.1770. All of them are listed in [CREDITS.md](../CREDITS.md).
