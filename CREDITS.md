# Credits

The code in `src/` was written for this project. It stands on ideas and tools from other people.

## Methods

| Used for | Source |
|---|---|
| Loudness | Recommendation ITU-R BS.1770 |
| Pitch | A. de Cheveigné and H. Kawahara, "YIN, a fundamental frequency estimator for speech and music", 2002 |
| Beats | dynamic programming over onset strength, as described by D. Ellis, "Beat Tracking by Dynamic Programming", 2007 |
| Feel | the idea that sound energy, movement and the pace of cuts raise a viewer's excitement: A. Hanjalic and L.-Q. Xu, "Affective video content representation and modeling", 2005. The formula here is my own |
| Where the eye goes next | places compared with their surroundings and competing for the next look: L. Itti, C. Koch and E. Niebur, "A model of saliency-based visual attention for rapid scene analysis", 1998. The code and the numbers here are my own |
| Getting bored of a place | M. Posner and Y. Cohen, "Components of visual orienting", 1984 |
| How long a look and a jump last | [Eye movement in scene viewing](https://en.wikipedia.org/wiki/Eye_movement_in_scene_viewing) (a rest is about 300 ms on average) and the [main sequence](https://pmc.ncbi.nlm.nih.gov/articles/PMC7880984) of eye jumps. Studies differ on the exact numbers |
| The bands of the ear | gammatone filters on the ERB scale of B. Glasberg and B. Moore, 1990 ([the scale](https://en.wikipedia.org/wiki/Equivalent_rectangular_bandwidth)) |
| From which side a sound comes | time between the ears for low sounds, level for high ones ([sound localization](https://en.wikipedia.org/wiki/Sound_localization)); only the first arrival counts ([precedence effect](https://en.wikipedia.org/wiki/Precedence_effect)) |

## Tools it calls

They are not included here. You install them yourself, and their own licences apply.

- [ffmpeg](https://ffmpeg.org/legal.html) opens the film and writes the pictures (LGPL or GPL, depending on the build). It runs as a separate program.
- [whisper.cpp](https://github.com/ggml-org/whisper.cpp) by Georgi Gerganov and contributors hears the words, inside ffmpeg (MIT).
- The speech models are [Whisper](https://github.com/openai/whisper) by OpenAI (MIT), converted by the whisper.cpp project.

## Pictures

The film in `docs/` is my own, and so is the drawing `docs/audience.svg`. Its letters are drawn after [Literata](https://github.com/googlefonts/literata) (SIL Open Font License 1.1).
