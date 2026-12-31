# Credits

The code in `src/` was written for this project. It stands on ideas and tools from other people.

## Methods

| Used for | Source |
|---|---|
| Loudness | Recommendation ITU-R BS.1770 |
| Pitch | A. de Cheveigné and H. Kawahara, "YIN, a fundamental frequency estimator for speech and music", 2002 |
| Beats | dynamic programming over onset strength, as described by D. Ellis, "Beat Tracking by Dynamic Programming", 2007 |
| Feel | the idea that sound energy, movement and the pace of cuts raise a viewer's excitement: A. Hanjalic and L.-Q. Xu, "Affective video content representation and modeling", 2005. The formula here is my own |

## Tools it calls

They are not included here. You install them yourself, and their own licences apply.

- [ffmpeg](https://ffmpeg.org/legal.html) opens the film and writes the pictures (LGPL or GPL, depending on the build). It runs as a separate program.
- [whisper.cpp](https://github.com/ggml-org/whisper.cpp) by Georgi Gerganov and contributors hears the words, inside ffmpeg (MIT).
- The speech models are [Whisper](https://github.com/openai/whisper) by OpenAI (MIT), converted by the whisper.cpp project.

## Pictures

The film in `docs/` is my own, and so is the drawing `docs/audience.svg`. Its letters are drawn after [Literata](https://github.com/googlefonts/literata) (SIL Open Font License 1.1).
