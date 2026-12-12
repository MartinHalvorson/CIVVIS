// civvis-clip-tool: what the win keeper (tools/ops/win_clips.py) has to know about a film
// before and after it is mastered, and one film out of the several a reloaded game leaves.
//
//   civvis-clip-tool info FILE               one JSON line: duration, width, height, fps, codec
//   civvis-clip-tool join OUT.mov IN IN...   the inputs end to end, nothing re-encoded;
//                                            one JSON line with each part's seconds
//   civvis-clip-tool frame FILE SECONDS OUT.png   the picture at that time, to look at
//   civvis-clip-tool change FILE x,y,w,h FROM UNTIL
//                                            when the rectangle (fractions of the frame) first
//                                            shows another picture than it does at FROM;
//                                            one JSON line, {"at": seconds} or {"at": null}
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

case "change" where args.count == 5:
    // A recording that starts before its game has loaded shows, where the CIVVIS page is,
    // the game before it: that game's result card, until the page turns to the new game
    // (2026-12-12: 1.15 s after the seat record). A master must not open on another
    // game's result, so the master step asks where the page turns.
    //
    // "Another picture" is a fifth of the rectangle changing at once. A clock that ticks
    // or a number that moves changes a cell or two of the 24 x 12 it is read as.
    let rect = args[2].split(separator: ",").compactMap { Double($0) }
    guard rect.count == 4, rect[0] >= 0, rect[1] >= 0, rect[2] > 0, rect[3] > 0,
          rect[0] + rect[2] <= 1.0005, rect[1] + rect[3] <= 1.0005,
          let from = Double(args[3]), let until = Double(args[4]), until > from else {
        fail("usage: civvis-clip-tool change FILE x,y,w,h FROM UNTIL (the rectangle as fractions of the frame)")
    }
    let film = open(args[1])
    let generator = AVAssetImageGenerator(asset: film.asset)
    generator.maximumSize = CGSize(width: 960, height: 960)
    generator.requestedTimeToleranceBefore = .zero
    generator.requestedTimeToleranceAfter = .zero
    let columns = 24, rows = 12
    func cells(_ seconds: Double) -> [Double]? {
        guard let image = try? generator.copyCGImage(at: CMTime(seconds: seconds, preferredTimescale: 600), actualTime: nil),
              let part = image.cropping(to: CGRect(x: rect[0] * Double(image.width), y: rect[1] * Double(image.height),
                                                   width: rect[2] * Double(image.width),
                                                   height: rect[3] * Double(image.height)).integral),
              let context = CGContext(data: nil, width: columns, height: rows, bitsPerComponent: 8,
                                      bytesPerRow: columns * 4, space: CGColorSpaceCreateDeviceRGB(),
                                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        context.interpolationQuality = .medium
        context.draw(part, in: CGRect(x: 0, y: 0, width: columns, height: rows))
        guard let data = context.data else { return nil }
        let bytes = data.bindMemory(to: UInt8.self, capacity: columns * rows * 4)
        return (0..<(columns * rows * 4)).map { Double(bytes[$0]) }
    }
    guard let base = cells(from) else { fail("no picture at \(from)s of \(args[1])") }
    func another(_ seconds: Double) -> Bool {
        guard let now = cells(seconds) else { return false }
        var changed = 0
        for cell in 0..<(columns * rows) {
            let at = cell * 4
            if abs(now[at] - base[at]) + abs(now[at + 1] - base[at + 1]) + abs(now[at + 2] - base[at + 2]) > 30 {
                changed += 1
            }
        }
        return changed * 5 >= columns * rows
    }
    let last = min(until, film.duration.seconds - 0.05)
    var found: Double? = nil
    var coarse = from + 0.5
    while coarse <= last + 0.001 {
        if another(coarse) {
            var fine = coarse - 0.4
            while fine < coarse - 0.001, !another(fine) { fine += 0.1 }
            found = min(fine, coarse)
            break
        }
        coarse += 0.5
    }
    emit(["at": found.map { ($0 * 100).rounded() / 100 } as Any? ?? NSNull()])

default:
    fail("usage: civvis-clip-tool info FILE | join OUT.mov IN IN... | frame FILE SECONDS OUT.png | change FILE x,y,w,h FROM UNTIL")
}
