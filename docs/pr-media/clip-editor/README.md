# Clip editor: test report

Test report, videos and audio for the clip editor changes in NoRiskClient/noriskclient-launcher#350, tested at commit `508ca9b`.
Only media and this report are added here; no code is changed.

![Editor: text, emoji, sticker, own GIF, blur, arrow](previews/editor-text-stickers.gif)

![Saved clip: slow motion, transitions, effects](previews/result-effects.gif)

## Result

Every feature saves correctly. The live preview has three problems on Linux, listed below.

| Checked | Result |
|---|---|
| Exports made directly with the engine, each one opened and measured | 40 of 40 correct |
| Launcher used with real mouse and keyboard input (Linux) | all tools, effects, shapes and exports work |
| Automatic tests: editor interface, video engine, launcher | all pass |
| Translations | 10 languages, no missing text |
| Sound against picture in the saved clips | at most 20 ms apart |

## Problems found

1. **The side panel cuts off the preview. New with #350.** At the default window size (1400x860) the Effects panel needs 997 px but has 466 px. The lower part of the preview and the "Fade in" / "Fade out" sliders cannot be reached, not even by scrolling. With the interface from before #350 the same window fits. In a trial, `height: auto` on the `clip-editor-columns` group fixed it. [Video](videos/bug-1-panel-cuts-off-preview.mp4)
2. **Preview playback stops at a transition or at a cut inside slow motion.** The clock stays still (for example at 0:06.20). It happened in 4 of 4 tries without changes to the page; a plain cut played on. The second video reports that it is playing, but its time does not move, and `usePlayback.ts` waits for it without a time limit. Why WebKit stalls is not known. The saved clip is correct. [Video](videos/bug-2-playback-stops-at-transition.mp4)
3. **The picture stands still after jumping while paused and then pressing play. Older than #350.** Sound and clock go on, but the held picture from `SeekFreeze.tsx` stays on top, because WebKit does not send `playing`. It happened in 7 of 8 jumps, the same with the interface from before #350. [Video](videos/bug-3-still-picture-after-jump.mp4)

Problems 2 and 3 were seen on a machine without a graphics card (WebKitGTK 2.52.6). Please check them once on a normal Linux desktop.

## Videos

| Editor in use | Saved clip |
|---|---|
| [Text, stickers, own GIF, blur, arrow](videos/01-text-stickers-tools.mp4) | [Result](videos/result-01-text-stickers.mp4) |
| [Zoom, slow motion, 5 transitions, 9 effects, fades](videos/02-effects-transitions-slow-motion.mp4) | [Result](videos/result-02-effects-transitions.mp4) |
| [Music](videos/03-music.mp4) | [Result](videos/result-03-music.mp4) |
| [Shapes, Discord 10 MB, GIF](videos/04-shapes-discord-gif-export.mp4) | [Result, 9:16](videos/result-04-vertical.mp4) |
| [Moments, undo, cancel an export, reopen a draft](videos/05-moments-undo-cancel-draft.mp4) | |

The editor videos were recorded with trial fixes for problems 1 and 3 switched on in the page. The three problem videos show the unchanged editor.

## Audio

[Original clip](audio/00-original.mp3) · [With music](audio/01-music-under-clip.mp3) · [Slow motion, transitions, fades](audio/02-slow-motion-transitions-fades.mp3) · [Voice only](audio/03-voice-only.mp3)

Separate tracks from one export: [game](audio/04-separate-track-game.mp3) · [microphone](audio/05-separate-track-microphone.mp3) · [music](audio/06-separate-track-music.mp3)

## All export looks

![Overview of the exported looks](previews/export-overview.jpg)

## Not tested

- Windows and macOS
- Real Minecraft recordings: the test clip is generated, with a flash and a tone every second so that timing can be measured
- Sharing and uploading
- How the sound is to listen to: it was only measured
- Blur in the live preview: it does not show on this machine, but it is correct in the saved clip
