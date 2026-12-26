# Clip editor: test report

Fixes for the live preview of the clip editor on Linux, on top of NoRiskClient/noriskclient-launcher#350, with a test report, videos and audio.

![Preview plays through slow motion, a transition and effects](previews/editor-plays-through.gif)

## Fixed

1. **The side panel cut off the preview.** The panel stretched the whole row, so the lower part of the picture and the "Fade in" / "Fade out" sliders were out of reach. Now the panel scrolls and the picture stays whole. This came with #350. [Before](videos/bug-1-panel-cuts-off-preview.mp4)
2. **Playback stopped at transitions, and at cuts from the second time on.** WebKitGTK stalls a video that was hidden with `visibility` and is then played again: 0 of 5 tries played on, with `opacity` 5 of 5. The second video is now hidden with `opacity`. Plain cuts already had this before #350; transitions triggered it on the first play. [Before](videos/bug-2-playback-stops-at-transition.mp4)
3. **The picture stood still after a jump while paused.** The held picture is now also released on `play`, because WebKitGTK does not always send `playing`. Before: the picture moved after 1 of 8 jumps, now after 8 of 8. The clip gallery uses the same code. This is older than #350. [Before](videos/bug-3-still-picture-after-jump.mp4)
4. **The loading ring stayed on top of a playing video.** It now goes away as soon as the clock moves.

## Tested

| Checked | Result |
|---|---|
| Launcher used with real mouse and keyboard input (Linux), with these fixes | all tools, effects, shapes and exports work |
| All 5 transitions, played twice each, and slow motion over a cut | play through |
| 1080p60 clip with a transition | plays and saves |
| Muting a track, choosing the bitrate | saved clip is correct |
| Clip editor interface tests, with these fixes | 94 of 94 pass |
| Exports made directly with the engine (#350, unchanged here) | 40 of 40 correct, sound at most 20 ms off |
| Engine and launcher tests, recording tests with a sound server (#350, unchanged here) | pass |

## Videos

| Editor in use | Saved clip |
|---|---|
| [Text, stickers, own GIF, blur, arrow](videos/01-text-stickers-tools.mp4) | [Result](videos/result-01-text-stickers.mp4) |
| [Zoom, slow motion, 5 transitions, 9 effects, fades](videos/02-effects-transitions-slow-motion.mp4), [played and saved](videos/03-play-through-and-save.mp4) | [Result](videos/result-02-effects-transitions.mp4) |
| [Music](videos/04-music.mp4) | [Result](videos/result-04-music.mp4) |
| [Shapes, Discord 10 MB, GIF](videos/05-shapes-discord-gif-export.mp4) | [Result, 9:16](videos/result-05-vertical.mp4) |
| [Moments, undo, cancel an export, reopen a draft](videos/06-moments-undo-cancel-draft.mp4) | |

## Audio

[Original clip](audio/00-original.mp3) · [With music](audio/01-music-under-clip.mp3) · [Slow motion, transitions, fades](audio/02-slow-motion-transitions-fades.mp3) · [Voice only](audio/03-voice-only.mp3)

Separate tracks from one export: [game](audio/04-separate-track-game.mp3) · [microphone](audio/05-separate-track-microphone.mp3) · [music](audio/06-separate-track-music.mp3)

## All export looks

![Overview of the exported looks](previews/export-overview.jpg)

## Still open

- On the test machine (no graphics card) the preview flashes black for 0.1 to 0.2 s when zoom, speed or an effect switches. Any style change on a playing video does this there. The saved clip is fine. Please check on a normal Linux desktop.
- Blur does not show in the live preview on that machine; it is correct in the saved clip.
- Not tested: Windows, macOS, real Minecraft recordings, sharing and uploading, the picture fix inside the clip gallery, and how the sound is to listen to (only measured).
