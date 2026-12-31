# Security

DIE Audience opens files with ffmpeg and writes a folder next to you. It sends nothing over the network.

With `--live` it records the one window you name and all the sound the computer plays, into a temporary folder. The folder is deleted when the timeline is written; the pictures in the output folder stay. If the program is killed halfway, look for `audience-live-...` in your temporary folder.

If a film can make it write somewhere else, run something, or read another file, please don't open a public issue. Use "Report a vulnerability" under the Security tab of this repository. I answer there.

A crash inside ffmpeg itself belongs to [the ffmpeg project](https://ffmpeg.org/security.html).
