# DIE Audience: let a language model watch a video

![The letters of AUDIENCE sit in a cinema and watch a ball fall, become a key and open a door. Below them the timeline is written, second by second.](docs/audience.svg)

The word was already in there: au**DIE**nce, the people who watch and listen. Detect, Illustrate, Explain.

A model that reads text and pictures cannot open a film. The usual way round is one frame every few seconds plus the subtitles, and then everything between the frames is lost: how a ball lands, whether a cut sits on the beat, the mouse pointer that crossed the screen.

DIE Audience looks at every frame and listens to the whole sound, and writes both into one timeline a model can read. The film up there is a real one, redrawn for this page, and the lines below it are its own, a little shortened. This is how it saw and heard those seven seconds:

![The score of the same film: colours, movement, cuts, sound, hits](docs/score.jpg)

## Install

You need [Rust](https://rustup.rs) and [ffmpeg](https://ffmpeg.org) on your PATH.

```
cargo install --git https://github.com/DIEAbdulHadi/die-audience
```

There are no crates to download. ffmpeg opens the file and writes the JPEGs; the seeing and hearing (block matching, camera fit, FFT, pitch, beat tracking) is plain Rust in `src/`.

## Use

```
audience film.mp4
```

makes a folder `film-seen` with:

| File | What it is |
|---|---|
| `timeline.txt` | the short report, for reading |
| `timeline.json` | everything it noticed, with start, end, kind and weight |
| `score.jpg` | the whole film on one line of time, picture above and sound below |
| `looks-1.jpg` ... | the chosen moments, with the path of each thing drawn on them |
| `close-1.jpg` ... | the place that matters in each of them, larger |

Give a model `timeline.txt` and the pictures. When a moment needs a closer look, ask for that piece alone:

```
audience film.mp4 --from 4 --to 5.5 --looks 30
```

| Option | |
|---|---|
| `--out DIR` | where the files go |
| `--looks N` | about how many looks |
| `--from S`, `--to S` | only this piece, in seconds |
| `--words MODEL` | a whisper.cpp model file, to hear the words too |
| `--all` | print the small things too |

## What you get

The film with the ball, the key and the door, as `timeline.txt` tells it:

```
0:00.00 to 0:07.23   hear  loudness  the sound is loud overall (-14.4 LUFS)
0:00.00 to 0:00.43   see   move      something orange (5% of the picture): top to bottom, down by 41% of the long side; starts softly, stops hard or leaves at speed
0:00.42              hear  hit       a sound that comes in and stays (rises 11 dB, centre 86 Hz)
0:00.43 to 0:01.23   see   move      something orange (6% of the picture): bottom to bottom, down by 4% of the long side; to and fro, turning 2 times
0:00.51 to 0:07.20   hear  music     music-like sound, steady notes held, no clear beat
0:00.60 to 0:00.80   see   camera    the view goes down by 7% of the height
0:01.47 to 0:01.93   see   tiny      only something tiny or faint moves: middle to lower left
0:01.73              see   change    something goes away: bottom, 31% wide and 10% high
0:02.30 to 0:02.37   see   change    something appears: middle, 38% wide and 15% high
0:03.53 to 0:03.57   see   change    something goes away: bottom, 56% wide and 5% high
0:04.20 to 0:04.27   see   sweep     a new picture comes in very fast, within 3 frames
0:04.88 to 0:05.62   hear  melody    a held note, C2 for 0.7 s (66 Hz)
0:04.97 to 0:05.33   see   move      something green (2% of the picture): upper right to top, left by 34% of the long side; starts at once, slows into place
```

The eye sees the ball reach the floor at 0:00.43. The ear hears it at 0:00.42. Neither knows about the other.

![Fifteen looks at the same film, with the paths of what moves drawn from violet to pink](docs/looks.jpg)

The line on a picture is the way something went until the next look, from violet to pink. Dots that are close together mean slow. The yellow box is the part shown in `close`.

## What it notices

**Eyes**

- cuts, wipes, dissolves, fades, flashes, and light that changes while the picture stays
- things that move: from where to where, how far, and how they start and land ("starts softly, goes 12% too far and comes back")
- the camera: push in, pull back, pan, roll
- things that appear, go away or change on the spot
- stillness, and the tiny thing that moves in it, such as a mouse pointer

**Ears**

- silence, overall loudness (LUFS) and its real changes, fades at the end
- sounds that begin suddenly, and what they are like: a low thump, a click, a ringing sound, a whoosh
- a steady beat and its tempo, held notes and melody with note names
- stretches that sound like a voice, and sound that travels from left to right
- the words that are said, with their times, if you give it a [whisper.cpp model](https://huggingface.co/ggerganov/whisper.cpp)

**Both together**

- how many cuts fall on the start of a sound or on the beat, next to how many would do so by chance

## How good is it?

I ran it on eleven short films I had on my disk (motion design, 3D, screen recordings) and compared.

- Cuts: in the three films with the most cuts it finds all 45 that ffmpeg's `scdet` finds, on the same frame. Where the two disagreed in the other films I looked at the frames one by one. `scdet` (at threshold 6) had called a splash of water and a fast camera swing cuts, and had missed four real ones.
- Loudness: within 0.1 LU of ffmpeg's `ebur128` on all nine films with sound.
- Words: in 45 seconds of quick English, with captions in the picture to compare, it misheard two places: the first word, and "for getting" as "forgetting". That was the `ggml-small-q5_1` model.
- Speed: a 57 second film in 720p takes about six seconds on an eight core laptop. Hearing the words takes about as long as the film.

Eleven films is a small test. If it gets one of yours wrong, open an issue with the timeline and tell me what really happens there.

## What it cannot do

- It has no idea what a thing is. "Something orange, 5% of the picture" is as far as it goes. The model that looks at the sheets has to say that it is a ball.
- Two things of the same colour that cross each other can swap paths.
- A very fast camera swing is told as many things that move the same way.
- Tempo can come out at half or double. "Sounds like a voice" is a guess from pitch and rhythm.
- Words come in phrases, and so do their times. I have tried English only.
- The words need an ffmpeg that was built with whisper (`ffmpeg -filters` lists it).
- Half an hour at once is the limit. Take longer films in pieces.

## Tests

`cargo test` makes its own pictures and sounds, so the truth is known: a card that slides 48 points, a camera that turns by 0.025, a click 120 times a minute, white noise that must have no melody.

## Take part

Films that it gets wrong are the best help. See [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

MIT, see [LICENSE](LICENSE). Methods and tools by other people are listed in [CREDITS.md](CREDITS.md). Made by [DIEAbdulHadi](https://www.dieabdulhadi.com).
