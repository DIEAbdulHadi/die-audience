# Contributing

The most useful thing you can send is a film that DIE Audience gets wrong.

## Report a mistake

Open an issue with

- the lines of `timeline.txt` that are wrong,
- what really happens there, and at which second,
- the film, or a short piece of it, if you are allowed to share it. If not, the size, frame rate and length help.

Please do not upload other people's films without their permission.

## Change the code

1. For anything larger than a small fix, open an issue first, so that we don't both build the same thing.
2. Write a test that fails without your change. The tests make their own pictures and sounds, so the right answer is known. `src/eyes/cuts.rs` and `src/ears/tests.rs` have many to copy from.
3. `cargo test` has to pass. Say in the pull request which films you tried it on and what changed in their timelines.

## House rules

- No crates. ffmpeg opens and writes files, everything else is written here.
- A threshold needs a reason: a test, or a film where the old one failed.
- Say less when unsure. A missing line is better than a wrong one.
- Sample films stay out of the repository.

By sending a change you agree that it is published under the MIT licence of this project.
