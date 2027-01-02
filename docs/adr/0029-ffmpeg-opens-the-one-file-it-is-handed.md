---
schema: adr/v1
id: adr-0029
kind: adr
title: "ffmpeg opens the one file it is handed"
status: accepted
date: 2027-01-02
tags:
  - arsenal
  - safety
provenance:
  origin: authored
---

# ADR 0029: ffmpeg opens the one file it is handed

ffmpeg is the third local program of the arsenal ([ADR 0027](0027-a-local-program-runs-from-the-command-line-only.md)). By
the decision of the owner it runs from the command line only, like jq and git, and not over HTTP, MCP or Rhai.

A media file is input from somebody else, and ffmpeg takes orders from some of them. A playlist and a list of parts name
further files and addresses. A QuickTime file can say that its samples lie in another file. ffmpeg decides by the
content what a file is, so a list can be called `film.mp4`. What ffmpeg finds there ends up in the new film, which
somebody then passes on.

## Decision

- **Five jobs, each an entry of the catalog**: `ffmpeg-probe`, `ffmpeg-convert`, `ffmpeg-cut`, `ffmpeg-audio` and
  `ffmpeg-picture`. Each has a fixed command line. Scaling is the value `height` of two of them. A value is a whole number or
  one of the two paths, and nobody names a filter, a codec, a format or an option.
- **weapon opens both files, and ffmpeg gets them open.** The film is its stdin and the new file its stdout, both as the
  way `fd:`. ffmpeg learns no path. jq gets the bytes through a pipe, and that is not enough here: an MP4 often has
  its list of contents at the end, and the list of a new one is written at the end and its place filled in later. Nobody can
  go back in a pipe. So the input has to be a file, and a pipe is refused.
- **The way `fd:` is the only one that is allowed, and nine formats are.** All nine hold everything themselves.
- **The new file is made by weapon and is new.** weapon creates it only where there is nothing, not even a link, and only
  with the ending of its format. When the run fails or is stopped, weapon removes it, because half a film looks like a whole one.
- **The guard says over the error output that the program may start**, which is a socket for these programs. Their stdin,
  where jq hears it, is the film.

## What closes what

| What a file or a surrounding can do | What closes it |
| --- | --- |
| a playlist (HLS, DASH), a list of parts (`concat`), SDP, a numbered series of pictures | `-format_whitelist` with `mov`, `matroska`, `avi`, `mpegts`, `ogg`, `mp3`, `flac`, `wav`, `aac` |
| `http`, `tcp`, `file`, `concat:`, `subfile:`, `crypto:`, `data:` | `-protocol_whitelist fd` |
| a QuickTime file whose samples lie in another file | ffmpeg follows it only with `-enable_drefs`, and the line above stands behind that |
| a name such as `concat:a\|b` or `http://…` as the input | weapon opens it as a file, and there is none |
| a device (`lavfi`, `avfoundation`) | `-f` is not offered before the input, and the list of formats has none |
| filters that read files or load programs and models (`movie`, `subtitles`, `lut3d`, `ladspa`, `frei0r`, `sendcmd`, `zmq`) | the only filter is `scale`, which weapon writes; a number goes into it |
| `FFREPORT`, which writes a file anywhere, `FFMPEG_DATADIR`, `http_proxy`, the paths of plug-ins | an empty environment and no home |
| reports, statistics, presets, attachments and cover pictures | no such option; `0:V` leaves out pictures that are attached |
| title, place, author and chapters of the film in the new one | `-map_metadata -1`, `-map_chapters -1`, `-sn`, `-dn` |
| the keys of somebody at the terminal, which ffmpeg obeys | `-nostdin` |
| a picture that is huge once unpacked | `-max_pixels` with 2^26 |

## Bounds

- **Time.** What makes a file may have up to an hour with `--seconds`, and has a minute without. A minute is short for a film,
  and nobody has to be asked for it, since the one who waits is the one at the command line. `ffmpeg-probe` has at most a
  minute, like jq.
- **The new file** may have 4 GiB. weapon looks five times a second and stops the run, so it can become a little larger
  in between. ffmpeg has `-fs`, but ends with 0 there, and a cut film would be taken for a whole one.
- **Threads.** Two to decode, two to encode and one for the filter. ffmpeg starts a few more of its own for reading
  and writing.
- **Memory is not bounded**, as with jq and git. `-max_alloc` bounds only a single block, and macOS has no limit that
  weapon could set.

## Which ffmpeg

ffmpeg 6.0 or newer, the first with `fd:`. An older one ends before it reads anything, since it knows no such way. So weapon
asks for no version. `ffmpeg-convert` needs an ffmpeg that was built with x264. The help and the source of 9.1 and the
source of 6.0, 6.1 and 7.0 were read, and the tests ran with 9.1 and, in CI, with the 8.0.1 of Ubuntu.

ffmpeg 6.0 ends with 1 whatever went wrong. Newer ones have codes that say more, and weapon explains those.

## Left out

- **A film from a pipe.** weapon could write it to a file first, which costs its size on the disk. Whoever needs it can do that.
- **Formats that name files**, so also every playlist that is harmless. No switch lets a list name only its neighbours.
- **Subtitles.** Some carry fonts and styles that a further library reads.
- **More than one input**, such as joining films or another sound. Each would need a file of its own.
- **Other codecs and formats, a rate, a crop.** Each needs a parameter of its own and can come later.
- **A cut at the exact moment.** It would have to convert; `ffmpeg-cut` starts at the key picture before it.

## Rejected

- **The new file over the output of weapon.** That is where the events go, as text.
- **A path for ffmpeg and `-n`.** ffmpeg would learn the path and decide by its ending, and between its look and its
  write somebody can put a file there.
- **A list of forbidden ways or formats.** The next version of ffmpeg has more of them.
- **A list of codecs.** No decoder opens a further file, and a film with a rare one would be refused.

## What it costs

- A damaged film can come out short with the exit code 0. The error output says so, and `means` points to it.
- A new film without a title still tells which version of ffmpeg made it.
- If the weapon that you started is killed by force (SIGKILL), ffmpeg ends with it, but a part of the new file stays.
- The bounds hold for ffmpeg itself. An ffmpeg with a hole in a decoder can read and send what your account can. Keep
  it up to date; weapon puts no sandbox around it.

## Held by

`crates/weapon/tests/media.rs`, where a plain ffmpeg first falls into each trap, `media.rs` in weapon-arsenal, which pins the
command lines, and `input.rs` and `guard.rs` in weapon-flow.
