# DIE Audience: let a language model watch a video

![The letters of AUDIENCE sit in a cinema and watch a ball fall, become a key and open a door. Below them the timeline is written, second by second.](docs/audience.svg)

The word was already in there: au**DIE**nce, the people who watch and listen. **DIE stands for Detect, Illustrate, Explain.**

* **Detect:** it measures every frame and the whole sound, and notes what changes and when.
* **Illustrate:** it draws the film as pictures, with the paths of what moved.
* **Explain:** it says each thing in a plain line with its time, which any model can read.

How a sound in a room ends up as a line of text, told without maths: [docs/how-it-works.md](docs/how-it-works.md).

Many models cannot open a film. One frame every few seconds plus the subtitles loses everything between the frames: how a ball lands, whether a cut sits on the beat, the mouse pointer that crossed the screen.

The film up there is a real one, redrawn for this page, and the lines below it are its own, a little shortened. This is how DIE Audience saw and heard those seven seconds:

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
| `eye.mp4` | with `--eye`: the film as the living eye had it |

When a moment needs a closer look, ask for that piece alone:

```
audience film.mp4 --from 4 --to 5.5 --looks 30
```

| Option | |
|---|---|
| `--out DIR` | where the files go |
| `--looks N` | about how many looks |
| `--from S`, `--to S` | only this piece, in seconds |
| `--words MODEL` | a whisper.cpp model file, to hear the words too |
| `--live TITLE` | watch an open window instead of a file (Windows) |
| `--for S` | how many seconds to watch it, 30 if you say nothing |
| `--area X,Y,W,H` | only this part of the window |
| `--all` | print the small things too |
| `--eye` | also watch with the living eye, see below |
| `--ear` | also listen with the living ear, see below |
| `--prompt` | also write `prompt.md`, ready to paste |
| `--fit N` | keep `prompt.md` within N characters |

## Watch what is playing right now

A film does not have to be a file. Let it play in a browser, a player or a call, and sit down in front of it:

```
audience --live "part of the window title" --for 30
```

It watches that one window and hears what the computer plays, once and at the speed it runs, the way a person would. Every picture and every packet of sound carries the time of the same clock, so a flash and its beep land together (within 0.06 seconds in my tests). When the timeline is written, the recording is deleted.

It looks at the window and not at the page, so the browser does not matter. I tried Chrome and Edge. Three things to know:

* Windows only for now, with ffmpeg 8.1 or newer.
* The window has to be in front. Browsers stop painting a page that is covered. The small picture-in-picture window of a browser stays in front by itself: `audience --live "Picture in picture"`.
* It hears everything the computer plays, so close the other noisy things first. Watch only what you are allowed to.

## The living eye

A camera sees the whole picture equally sharp, frame after frame. An eye does not. It is sharp in one small place, and the rest is only felt. It rests there for a moment, jumps, and is blind while it jumps. So I built one:

```
audience film.mp4 --eye
```

![Four moments of a painted summer field. The ring is where the eye is. A paper plane comes in from the left, and the ring goes along with it across the sky. A red balloon rises out of the grass, and the ring is there. At the end it is high in the sky with the balloon.](docs/eye.jpg)

The ring is where it looks, the violet line is the way it came. It finds the paper plane, goes along with it, and when the balloon rises from the grass it jumps there. Nobody told it to.

How it decides:

* It takes light as contrast and gets used to what stays the same, so a change speaks louder than a bright wall.
* Every place is compared with its surroundings. When the whole picture moves, no single place shouts.
* The places compete for the next look. A place it has just looked at gets boring for a second or two.
* It holds on to a thing that moves and goes along with it.
* A sudden sound makes it jump sooner. With `--ear` too, it is called by the sounds the ear turned to.
* It remembers the scene. When the picture no longer fits, it notes that something new begins.

What it did is in the timeline (`the eye looks top: something changed or moved there`), and `eye.mp4` shows it: sharp where it looked, soft everywhere else. The pink line at the bottom grows when the picture surprises it. `eye.mp4` is a copy of your film with its sound, so with `--live` delete it when you are done.

It is made after how eyes work. I have not compared it with recordings of where people look, so take it as one possible viewer, not as proof of what an audience will see. It goes to change and contrast, and it does not know a face from a wall.

## The living ear

An ear does not hear a wave. It hears many pitches side by side, it notices what begins far more than what stays, and it knows from which side a sound came. This one works like that:

```
audience film.mp4 --ear
```

* 40 bands from low to high for each ear, close together where our ears are fine and wide where they are not.
* A band gets tired of what stays. A steady hum fades away, and a quiet click over it is heard.
* Low sounds get their side from which ear heard them first, high sounds from which ear heard them louder. Only the first arrival is asked, so an echo does not move the sound.
* What begins within 30 milliseconds is one sound, unless it clearly comes from two sides at once.
* It is with one sound at a time, and it lets go when that sound gets dull.

You get lines like `the ear turns to a low sound on the left: it stands out over what goes on`, and one sentence at the top that counts what came from which side. A film with its sound in one channel is heard in the middle.

I tested it with sounds I made, where I know what the right answer is. I have not compared it with what people say they hear, and it does not know a voice from a door.

## Use it with any assistant

**It can only read:** run `audience film.mp4 --prompt`, paste `film-seen/prompt.md`, type your question at the end, and attach the pictures it names if the assistant takes pictures. For a small free model add `--fit 6000`; the smallest things are left out first, and the text says how many lines are missing.

**It can run commands:** paste [PROMPT.md](PROMPT.md). It checks what is installed, asks before installing anything, and does the rest.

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
- with `--eye`: where a living eye would rest, what it follows, and where something new begins

**Ears**

- silence, overall loudness (LUFS) and its real changes, fades at the end
- sounds that begin suddenly, and what they are like: a low thump, a click, a ringing sound, a whoosh. When one tone stands out, its frequency and note
- a steady beat and its tempo, held notes and melody with note names
- stretches that sound like a voice, and sound that travels from left to right
- with `--ear`: which sounds a living ear would turn to, from which side they come, and why
- the words that are said, with their times, if you give it a [whisper.cpp model](https://huggingface.co/ggerganov/whisper.cpp)

**Feel**

- where the film is calm, where it builds, where it peaks and where it lets go, and what does it: louder, more movement, quicker cuts
- the strongest and the calmest moment, at the top of the report, and the whole curve at the bottom of `score.jpg`

The first film it felt was one of my own, about a storm. The report said: strongest at 4.8 seconds. The big storm comes at 52. That is now being repaired.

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
- The feel line says how awake a film keeps you, from sound, movement and cuts. It does not know whether a scene is sad or funny, and a silent stare that makes you hold your breath counts as calm.
- The living eye takes in one place at a time and does not yet put the whole scene together, the way you do without thinking. That is what I want to build next.
- Two things of the same colour that cross each other can swap paths.
- A very fast camera swing is told as many things that move the same way.
- A main tone is told only from 200 Hz up, and only one: not the chord, not the colour of the sound.
- Tempo can come out at half or double. "Sounds like a voice" is a guess from pitch and rhythm.
- Words come in phrases, and so do their times. I have tried English only.
- The words need an ffmpeg that was built with whisper (`ffmpeg -filters` lists it).
- A film may be as long as you like: 49 minutes at 360 by 640 took two and a half minutes on an eight core laptop, and the program itself stayed under 100 MB (ffmpeg, which reads the film, comes on top). `--live` stops after half an hour.

## Tests

`cargo test` makes its own pictures and sounds, so the truth is known: a card that slides 48 points, a camera that turns by 0.025, a click 120 times a minute, white noise that must have no melody, a spot that appears at the edge and has to pull the eye.

## Take part

Films that it gets wrong are the best help. See [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

MIT, see [LICENSE](LICENSE). Methods and tools by other people are listed in [CREDITS.md](CREDITS.md). Made by [DIEAbdulHadi](https://www.dieabdulhadi.com).
