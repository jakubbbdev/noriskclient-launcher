import AVFoundation
import CoreImage

struct JoinPiece {
    let start: Int, frames: Int
    var fadeIn: Int, fadeOut: Int
    var end: Int { start + frames }
}

func joinPieces(_ lengths: [Double], fps: Int, transition: String, fade: Double) -> [JoinPiece] {
    let rate = Double(fps)
    let length = min(1.5, max(0, fade))
    let wanted: Int
    switch transition {
    case "crossfade": wanted = Int((length * rate).rounded())
    case "dip": wanted = Int((length * rate / 2).rounded())
    default: wanted = 0
    }
    var pieces: [JoinPiece] = []
    for seconds in lengths {
        let frames = max(1, Int((seconds * rate).rounded(.down)))
        guard let before = pieces.last else {
            pieces.append(JoinPiece(start: 0, frames: frames, fadeIn: 0, fadeOut: 0))
            continue
        }
        let shared = min(wanted, min(before.frames / 2, frames / 2))
        pieces[pieces.count - 1].fadeOut = shared
        let start = before.end - (transition == "crossfade" ? shared : 0)
        pieces.append(JoinPiece(start: start, frames: frames, fadeIn: shared, fadeOut: 0))
    }
    return pieces
}

func joinSize(shape: String?, lines: Double?, first: (width: Int, height: Int)) -> (width: Int, height: Int) {
    let ratio: (across: Int, down: Int)
    switch shape {
    case "landscape": ratio = (across: 16, down: 9)
    case "portrait": ratio = (across: 9, down: 16)
    case "square": ratio = (across: 1, down: 1)
    default: ratio = (across: max(2, first.width), down: max(2, first.height))
    }
    let short = max(16, lines.map { Int(min(2160, max(0, $0))) } ?? min(first.width, first.height))
    if lines == nil, shape == nil || shape == "source" { return (width: ratio.across & ~1, height: ratio.down & ~1) }
    if ratio.across >= ratio.down { return (width: (short * ratio.across / ratio.down) & ~1, height: short & ~1) }
    return (width: short & ~1, height: (short * ratio.down / ratio.across) & ~1)
}

struct JoinClip {
    let asset: AVAsset
    let video: AVAssetTrack
    let audio: AVAssetTrack?
    let from: Double, length: Double
    let width: Int, height: Int
    let fps: Float
}

@available(macOS 15.0, *)
func joinClip(_ part: [String: Any]) async throws -> JoinClip {
    guard let source = part["source"] as? String else { throw failure("A clip of the montage has no path.") }
    let asset = AVURLAsset(url: URL(fileURLWithPath: source))
    guard let video = try await asset.loadTracks(withMediaType: .video).first else { throw failure("\(source) has no video track.") }
    let audio = try await asset.loadTracks(withMediaType: .audio).first
    let duration = try await video.load(.timeRange).end.seconds
    guard duration.isFinite, duration > 0 else { throw failure("\(source) has no readable duration.") }
    let from = max(0, part.number("start_seconds") ?? 0)
    let to = min(duration, part.number("end_seconds") ?? duration)
    guard to - from >= 0.5 else { throw failure("Every part of a montage has to be at least 0.5 seconds long.") }
    let bounds = CGRect(origin: .zero, size: try await video.load(.naturalSize)).applying(try await video.load(.preferredTransform))
    let fps = try await video.load(.nominalFrameRate)
    return JoinClip(asset: asset, video: video, audio: audio, from: from, length: to - from,
                    width: max(1, Int(bounds.width)), height: max(1, Int(bounds.height)), fps: fps)
}

@available(macOS 15.0, *)
func backdropped(_ clip: JoinClip, width: Int, height: Int, frame: CMTime, to url: URL) async throws -> AVAsset {
    guard let backdrop = Backdrop(width: clip.width, height: clip.height, ratio: (width, height)) else {
        throw failure("A \(clip.width)x\(clip.height) clip does not fit into \(width)x\(height).")
    }
    let composition = AVMutableComposition()
    let range = CMTimeRange(start: seconds(clip.from), end: seconds(clip.from + clip.length))
    _ = try await addTrack(clip.video, to: composition, range: range)
    let video = try await AVMutableVideoComposition.videoComposition(with: composition) { request in
        request.finish(with: backdrop.compose(request.sourceImage), context: nil)
    }
    video.renderSize = CGSize(width: backdrop.width, height: backdrop.height)
    video.frameDuration = frame
    try await export(composition, to: url, preset: AVAssetExportPresetHighestQuality, video: video)
    return AVURLAsset(url: url)
}

@available(macOS 15.0, *)
func joinMedia(_ message: [String: Any]) async throws {
    guard let path = message["destination"] as? String else { throw failure("The montage has no destination.") }
    let parts = message["parts"] as? [[String: Any]] ?? []
    guard parts.count >= 2, parts.count <= 50 else { throw failure("\(parts.count) clips cannot be joined.") }
    let transition = message["transition"] as? String ?? "cut"
    let crossfade = transition == "crossfade"

    var clips: [JoinClip] = []
    for part in parts { clips.append(try await joinClip(part)) }
    defer { withExtendedLifetime(clips) {} }
    let fastest = clips.map { $0.fps.isFinite && $0.fps >= 1 ? Int($0.fps.rounded()) : 1 }.max() ?? 60
    let fps = min(60, fastest)
    let pieces = joinPieces(clips.map { $0.length }, fps: fps, transition: transition, fade: message.number("transition_seconds") ?? 0)
    let total = pieces.last?.end ?? 0
    guard total <= fps * 30 * 60 else { throw failure("The montage is too long for one video.") }
    let size = joinSize(shape: message["shape"] as? String, lines: message.number("lines"), first: (width: clips[0].width, height: clips[0].height))
    let moment = { (frame: Int) -> CMTime in CMTime(value: CMTimeValue(frame), timescale: CMTimeScale(fps)) }
    let span = { (from: Int, to: Int) -> CMTimeRange in CMTimeRange(start: moment(from), end: moment(to)) }

    let temp = try temporaryDirectory(); defer { try? FileManager.default.removeItem(at: temp) }
    let composition = AVMutableComposition()
    var pictures: [AVMutableCompositionTrack] = []
    var sounds: [AVMutableCompositionTrack] = []
    for _ in 0..<2 {
        guard let picture = composition.addMutableTrack(withMediaType: .video, preferredTrackID: kCMPersistentTrackID_Invalid),
              let sound = composition.addMutableTrack(withMediaType: .audio, preferredTrackID: kCMPersistentTrackID_Invalid)
        else { throw failure("Could not create a media track.") }
        pictures.append(picture); sounds.append(sound)
    }

    var transforms: [CGAffineTransform] = []
    var fitted: [AVAsset] = []
    defer { withExtendedLifetime(fitted) {} }
    for (index, clip) in clips.enumerated() {
        try Task.checkCancellation()
        let piece = pieces[index]
        let wanted = CMTimeRange(start: moment(piece.start), duration: moment(piece.frames))
        var video = clip.video
        var from = seconds(clip.from)
        let wide = Double(clip.width) * Double(size.height), tall = Double(clip.height) * Double(size.width)
        if abs(wide - tall) > max(wide, tall) * 0.01 {
            let asset = try await backdropped(clip, width: size.width, height: size.height, frame: moment(1), to: temp.appendingPathComponent("part-\(index).mp4"))
            guard let track = try await asset.loadTracks(withMediaType: .video).first else { throw failure("A clip could not be fitted into the montage.") }
            fitted.append(asset); video = track; from = .zero
        }
        let available = CMTimeRangeGetIntersection(CMTimeRange(start: from, duration: wanted.duration), otherRange: try await video.load(.timeRange))
        guard available.duration > .zero else { throw failure("A clip of the montage has no frames in its range.") }
        let picture = pictures[index % 2]
        do { try picture.insertTimeRange(available, of: video, at: wanted.start) }
        catch { throw failure("Could not insert a clip track: \(error.localizedDescription)") }
        if available.duration != wanted.duration {
            picture.scaleTimeRange(CMTimeRange(start: wanted.start, duration: available.duration), toDuration: wanted.duration)
        }
        if let audio = clip.audio {
            try await place(audio, into: sounds[index % 2], from: clip.from, to: clip.from + wanted.duration.seconds, at: wanted.start.seconds)
        }
        let turned = try await video.load(.preferredTransform)
        let bounds = CGRect(origin: .zero, size: try await video.load(.naturalSize)).applying(turned)
        transforms.append(turned
            .concatenating(CGAffineTransform(translationX: -bounds.minX, y: -bounds.minY))
            .concatenating(CGAffineTransform(scaleX: CGFloat(size.width) / bounds.width, y: CGFloat(size.height) / bounds.height)))
    }

    let layer = { (index: Int) -> AVMutableVideoCompositionLayerInstruction in
        let result = AVMutableVideoCompositionLayerInstruction(assetTrack: pictures[index % 2])
        result.setTransform(transforms[index], at: .zero)
        return result
    }
    var instructions: [AVMutableVideoCompositionInstruction] = []
    let show = { (range: CMTimeRange, layers: [AVMutableVideoCompositionLayerInstruction]) -> Void in
        guard range.duration > .zero else { return }
        let instruction = AVMutableVideoCompositionInstruction()
        instruction.timeRange = range
        instruction.layerInstructions = layers
        instructions.append(instruction)
    }
    for (index, piece) in pieces.enumerated() {
        let alone = layer(index)
        if !crossfade, piece.fadeIn > 0 {
            alone.setOpacityRamp(fromStartOpacity: 0, toEndOpacity: 1, timeRange: span(piece.start, piece.start + piece.fadeIn))
        }
        if !crossfade, piece.fadeOut > 0 {
            alone.setOpacityRamp(fromStartOpacity: 1, toEndOpacity: 0, timeRange: span(piece.end - piece.fadeOut, piece.end))
        }
        show(span(piece.start + (crossfade ? piece.fadeIn : 0), piece.end - (crossfade ? piece.fadeOut : 0)), [alone])
        if crossfade, piece.fadeOut > 0, index + 1 < pieces.count {
            let shared = span(piece.end - piece.fadeOut, piece.end)
            let leaving = layer(index)
            leaving.setOpacityRamp(fromStartOpacity: 1, toEndOpacity: 0, timeRange: shared)
            show(shared, [leaving, layer(index + 1)])
        }
    }
    let video = AVMutableVideoComposition()
    video.instructions = instructions
    video.renderSize = CGSize(width: size.width, height: size.height)
    video.frameDuration = moment(1)

    var volumes: [AVMutableAudioMixInputParameters] = []
    for (lane, sound) in sounds.enumerated() {
        guard !sound.segments.isEmpty else { composition.removeTrack(sound); continue }
        let volume = AVMutableAudioMixInputParameters(track: sound)
        for (index, piece) in pieces.enumerated() where index % 2 == lane {
            let start = moment(piece.start), end = moment(piece.end)
            if index == 0 {
                volume.setVolume(1, at: start)
            } else {
                let rise = seconds(max(0.005, moment(piece.fadeIn).seconds))
                volume.setVolumeRamp(fromStartVolume: 0, toEndVolume: 1, timeRange: CMTimeRange(start: start, duration: rise))
            }
            if index + 1 < pieces.count {
                let fall = seconds(max(0.005, moment(piece.fadeOut).seconds))
                volume.setVolumeRamp(fromStartVolume: 1, toEndVolume: 0, timeRange: CMTimeRange(start: end - fall, duration: fall))
            }
        }
        volumes.append(volume)
    }
    let mix = AVMutableAudioMix()
    mix.inputParameters = volumes

    let destination = URL(fileURLWithPath: path)
    try await export(composition, to: destination, preset: AVAssetExportPresetHighestQuality, mix: volumes.isEmpty ? nil : mix, video: video,
                     limit: message.number("max_bytes").map { Int64($0) }, progress: (source: path, destination: path))
    emit("clips_joined", ["path": path, "sources": parts.compactMap { $0["source"] as? String }, "width": size.width, "height": size.height,
                          "fps": fps, "durationSeconds": moment(total).seconds, "sizeBytes": fileSize(destination)])
}
