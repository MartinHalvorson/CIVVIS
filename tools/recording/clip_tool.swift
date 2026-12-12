// civvis-clip-tool: what the win keeper (tools/ops/win_clips.py) has to know about a film
// before and after it is mastered, and one film out of the several a reloaded game leaves.
//
//   civvis-clip-tool info FILE               one JSON line: duration, width, height, fps, codec
//   civvis-clip-tool join OUT.mov IN IN...   the inputs end to end, nothing re-encoded;
//                                            one JSON line with each part's seconds
//   civvis-clip-tool frame FILE SECONDS OUT.png   the picture at that time, to look at
//
// Build: swiftc -swift-version 5 -O clip_tool.swift -o civvis-clip-tool
import AVFoundation
import AppKit
import Foundation

func fail(_ msg: String) -> Never {
    FileHandle.standardError.write((msg + "\n").data(using: .utf8)!)
    exit(1)
}

func emit(_ value: [String: Any]) {
    guard let data = try? JSONSerialization.data(withJSONObject: value, options: [.sortedKeys]) else {
        fail("cannot write the answer")
    }
    print(String(data: data, encoding: .utf8)!)
}

struct Film {
    let asset: AVURLAsset
    let track: AVAssetTrack
    let duration: CMTime
    let size: CGSize
    let fps: Float
    let codec: String
}

func open(_ path: String) -> Film {
    guard FileManager.default.fileExists(atPath: path) else { fail("no film at \(path)") }
    let asset = AVURLAsset(url: URL(fileURLWithPath: path))
    let ready = DispatchSemaphore(value: 0)
    var film: Film?
    Task {
        defer { ready.signal() }
        guard let track = try? await asset.loadTracks(withMediaType: .video).first,
              let duration = try? await asset.load(.duration),
              let size = try? await track.load(.naturalSize),
              let fps = try? await track.load(.nominalFrameRate),
              let formats = try? await track.load(.formatDescriptions) else { return }
        var codec = ""
        if let format = formats.first {
            let code = CMFormatDescriptionGetMediaSubType(format)
            codec = String(bytes: [24, 16, 8, 0].map { UInt8((code >> $0) & 0xff) }, encoding: .ascii) ?? ""
        }
        film = Film(asset: asset, track: track, duration: duration, size: size, fps: fps, codec: codec)
    }
    ready.wait()
    guard let opened = film, opened.duration.seconds > 0 else { fail("no video to read in \(path)") }
    return opened
}

let args = Array(CommandLine.arguments.dropFirst())
switch args.first {
case "info" where args.count == 2:
    let film = open(args[1])
    emit(["duration": film.duration.seconds, "width": Int(film.size.width), "height": Int(film.size.height),
          "fps": Double(film.fps), "codec": film.codec])

case "join" where args.count >= 3:
    let comp = AVMutableComposition()
    guard let track = comp.addMutableTrack(withMediaType: .video, preferredTrackID: kCMPersistentTrackID_Invalid) else {
        fail("cannot add a composition track")
    }
    var cursor = CMTime.zero
    var parts: [Double] = []
    for path in args.dropFirst(2) {
        let film = open(path)
        do {
            try track.insertTimeRange(CMTimeRange(start: .zero, duration: film.duration), of: film.track, at: cursor)
        } catch { fail("cannot add \(path): \(error)") }
        cursor = cursor + film.duration
        parts.append(film.duration.seconds)
    }
    let out = URL(fileURLWithPath: args[1])
    try? FileManager.default.removeItem(at: out)
    guard let export = AVAssetExportSession(asset: comp, presetName: AVAssetExportPresetPassthrough) else {
        fail("no export session")
    }
    export.outputURL = out
    export.outputFileType = .mov
    let done = DispatchSemaphore(value: 0)
    export.exportAsynchronously { done.signal() }
    done.wait()
    if export.status != .completed { fail("join failed: \(String(describing: export.error))") }
    emit(["parts": parts, "duration": cursor.seconds])

case "frame" where args.count == 4:
    guard let seconds = Double(args[2]) else { fail("bad time '\(args[2])'") }
    let film = open(args[1])
    let generator = AVAssetImageGenerator(asset: film.asset)
    generator.requestedTimeToleranceBefore = CMTime(seconds: 0.1, preferredTimescale: 600)
    generator.requestedTimeToleranceAfter = CMTime(seconds: 0.1, preferredTimescale: 600)
    guard let image = try? generator.copyCGImage(at: CMTime(seconds: seconds, preferredTimescale: 600), actualTime: nil),
          let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else {
        fail("no picture at \(seconds)s of \(args[1])")
    }
    do { try png.write(to: URL(fileURLWithPath: args[3])) } catch { fail("cannot write \(args[3]): \(error)") }
    emit(["width": image.width, "height": image.height])

default:
    fail("usage: civvis-clip-tool info FILE | join OUT.mov IN IN... | frame FILE SECONDS OUT.png")
}
