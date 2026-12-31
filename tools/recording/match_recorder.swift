// Records one application's main window (title bar cropped off) to 4K HEVC.
// It filmed Series 1 to 5 of docs/SERIES.md. tools/recording/film_table.py builds and runs it.
//   match-recorder --pid N --out FILE.mp4 --sidecar FILE.json [--fps 60] [--bitrate 24000000] [--sound yes]
//   match-recorder --pid N --probe FILE.png        one still, to check the framing
//   match-recorder --check yes                     exit 0 if this process may record the screen, 6 if not
// SIGINT/SIGTERM ends the film cleanly. The file is fragmented, so a crash keeps what was filmed.
// The window itself is filmed, not the display: the film goes on under other windows and on another Space.
import AppKit
import AVFoundation
import CoreMedia
import Foundation
import ScreenCaptureKit

setvbuf(stdout, nil, _IOLBF, 0)
func say(_ s: String) { print("\(ISO8601DateFormatter().string(from: Date())) \(s)") }
var opts: [String: String] = [:]
var argv = Array(CommandLine.arguments.dropFirst())
while argv.count >= 2 { opts[argv[0]] = argv[1]; argv.removeFirst(2) }
if opts["--check"] != nil {
    let allowed = CGPreflightScreenCaptureAccess()
    say(allowed ? "may record the screen" : "may not record the screen")
    exit(allowed ? 0 : 6)
}
guard let pidText = opts["--pid"], let pid = Int32(pidText) else { say("need --pid"); exit(2) }
let fps = Int(opts["--fps"] ?? "60")!, bitrate = Int(opts["--bitrate"] ?? "24000000")!
let titleBar = Double(opts["--title-bar"] ?? "28")!
let sound = opts["--sound"] == "yes"     // the application's own sound, as AAC beside the picture
_ = NSApplication.shared
let activity = ProcessInfo.processInfo.beginActivity(options: .userInitiatedAllowingIdleSystemSleep, reason: "Film the game window")

func gameWindow() async throws -> SCWindow? {
    let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: false)
    return content.windows.filter { $0.owningApplication?.processID == pid && $0.frame.width > 600 && $0.frame.height > 400 }
        .max { $0.frame.width * $0.frame.height < $1.frame.width * $1.frame.height }
}

// A window that fills a display has no title bar.
func bar(_ f: CGRect) -> Double {
    var ids = [CGDirectDisplayID](repeating: 0, count: 16), count: UInt32 = 0
    CGGetActiveDisplayList(16, &ids, &count)
    return ids.prefix(Int(count)).contains { CGDisplayBounds($0).size == f.size } ? 0 : titleBar
}

// The game's picture on the display, in points: 16:9, centred in the window under its title bar.
func picture(_ f: CGRect) -> CGRect {
    let top = bar(f), w = f.width, h = f.height - top, unit = min(w / 16, h / 9)
    return CGRect(x: f.minX + (w - unit * 16) / 2, y: f.minY + top + (h - unit * 9) / 2, width: unit * 16, height: unit * 9)
}

func configuration(_ source: CGRect) -> SCStreamConfiguration {
    let c = SCStreamConfiguration()
    c.width = 3840; c.height = 2160
    c.sourceRect = source
    c.scalesToFit = true
    c.preservesAspectRatio = false
    c.minimumFrameInterval = CMTime(value: 1, timescale: CMTimeScale(fps))
    c.pixelFormat = kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
    c.colorSpaceName = CGColorSpace.itur_709
    c.colorMatrix = CGDisplayStream.yCbCrMatrix_ITU_R_709_2
    c.showsCursor = false
    c.capturesAudio = sound
    if sound { c.sampleRate = 48_000; c.channelCount = 2 }
    c.ignoreShadowsSingleWindow = true
    c.queueDepth = 8
    return c
}

func liveWindow(_ id: CGWindowID) -> (frame: CGRect, onScreen: Bool)? {
    guard let all = CGWindowListCopyWindowInfo([.optionIncludingWindow], id) as? [[String: Any]],
          let item = all.first, let b = item[kCGWindowBounds as String] as? NSDictionary,
          let frame = CGRect(dictionaryRepresentation: b as CFDictionary) else { return nil }
    return (frame, item[kCGWindowIsOnscreen as String] as? Bool == true)
}

// A game on another Space can deliver bursts separated by 800 ms. With a
// 200 ms poll, waiting 750 ms can miss every pause. Leave quiet menus on the
// current Space at their usual rate and ask sooner when the window is away.
func needsWindowSample(idle: TimeInterval, onScreen: Bool) -> Bool {
    idle >= (onScreen ? 0.75 : 0.25)
}

// A window moved between displays can send thousands of fresh timestamps for
// the same picture. Check a small grid of luma samples on the actual film.
// A quiet menu is normal. Only the table knows whether orders were issued.
struct PictureWatch {
    private var anchor = [UInt8]()
    private var sampled = -Double.infinity, reported = -Double.infinity
    private var changed: TimeInterval?

    mutating func see(_ image: CVPixelBuffer, at now: TimeInterval) {
        guard now - sampled >= 0.3 else { return }
        sampled = now
        guard CVPixelBufferGetPixelFormatType(image) == kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
              CVPixelBufferLockBaseAddress(image, .readOnly) == kCVReturnSuccess else {
            changed = nil
            return
        }
        defer { CVPixelBufferUnlockBaseAddress(image, .readOnly) }
        guard let plane = CVPixelBufferGetBaseAddressOfPlane(image, 0) else { changed = nil; return }
        let width = CVPixelBufferGetWidthOfPlane(image, 0), height = CVPixelBufferGetHeightOfPlane(image, 0)
        let stride = CVPixelBufferGetBytesPerRowOfPlane(image, 0)
        var picture = [UInt8]()
        picture.reserveCapacity(96 * 54)
        var differences = 0
        for y in 0..<54 {
            let row = plane.advanced(by: ((2 * y + 1) * height / 108) * stride).assumingMemoryBound(to: UInt8.self)
            for x in 0..<96 {
                let value = row[(2 * x + 1) * width / 192]
                if !anchor.isEmpty, abs(Int(value) - Int(anchor[picture.count])) >= 8 { differences += 1 }
                picture.append(value)
            }
        }
        // Compare to the last different picture so gradual changes count.
        if changed == nil || differences >= 8 {
            anchor = picture
            changed = now
            if reported.isFinite {
                say("picture moving")
                reported = -Double.infinity
            }
        }
    }

    mutating func still(at now: TimeInterval) -> TimeInterval? {
        guard let changed, now - changed >= 6, now - reported >= 2 else { return nil }
        reported = now
        return changed
    }
}

final class Film: NSObject, SCStreamOutput, SCStreamDelegate {
    let writer: AVAssetWriter, input: AVAssetWriterInput
    let voice: AVAssetWriterInput?
    let lock = NSLock()
    var picture = PictureWatch()
    var frames = 0, dropped = 0, firstPTS = CMTime.invalid, lastPTS = CMTime.invalid, firstWall = 0.0
    var lastStream = ProcessInfo.processInfo.systemUptime, stills = 0, missed = 0, pending = false, closing = false
    var ended: ((String) -> Void)?
    init(_ url: URL, _ c: SCStreamConfiguration) throws {
        writer = try AVAssetWriter(outputURL: url, fileType: .mp4)
        writer.movieFragmentInterval = CMTime(seconds: 10, preferredTimescale: 600)
        input = AVAssetWriterInput(mediaType: .video, outputSettings: [
            AVVideoCodecKey: AVVideoCodecType.hevc, AVVideoWidthKey: c.width, AVVideoHeightKey: c.height,
            AVVideoColorPropertiesKey: [AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2,
                                        AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2,
                                        AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2],
            AVVideoCompressionPropertiesKey: [AVVideoAverageBitRateKey: bitrate, AVVideoExpectedSourceFrameRateKey: fps,
                                              AVVideoMaxKeyFrameIntervalDurationKey: 2, AVVideoAllowFrameReorderingKey: true]])
        input.expectsMediaDataInRealTime = true
        writer.add(input)
        voice = sound ? AVAssetWriterInput(mediaType: .audio, outputSettings: [
            AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: 48_000, AVNumberOfChannelsKey: 2, AVEncoderBitRateKey: 192_000]) : nil
        if let voice { voice.expectsMediaDataInRealTime = true; writer.add(voice) }
        guard writer.startWriting() else { throw writer.error ?? NSError(domain: "writer", code: 1) }
        super.init()
    }
    func stream(_ s: SCStream, didOutputSampleBuffer b: CMSampleBuffer, of type: SCStreamOutputType) {
        if type == .audio {
            lock.lock(); defer { lock.unlock() }
            if !closing, let voice, firstPTS.isValid, b.isValid, CMSampleBufferGetPresentationTimeStamp(b) >= firstPTS,
               voice.isReadyForMoreMediaData { voice.append(b) }
            return
        }
        guard type == .screen, b.isValid, CMSampleBufferGetImageBuffer(b) != nil,
              let info = (CMSampleBufferGetSampleAttachmentsArray(b, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]])?.first,
              let raw = info[.status] as? Int, SCFrameStatus(rawValue: raw) == .complete else { return }
        lock.lock(); defer { lock.unlock() }
        append(b, still: false)
    }

    // On another Space a window can keep drawing but send the stream just two frames a minute.
    // Ask for individual frames of that same window until the stream comes back. Never film the desktop.
    func checkStream(_ filter: SCContentFilter, _ source: @autoclosure () -> CGRect, onScreen: Bool) {
        func quiet() -> Bool {
            needsWindowSample(idle: ProcessInfo.processInfo.systemUptime - self.lastStream, onScreen: onScreen)
        }
        lock.lock()
        let now = Date().timeIntervalSince1970
        if !closing, let since = picture.still(at: now) { say("picture still \(since) \(now)") }
        guard !closing, !pending, quiet() else { lock.unlock(); return }
        pending = true
        lock.unlock()
        let c = configuration(source())
        c.capturesAudio = false
        SCScreenshotManager.captureSampleBuffer(contentFilter: filter, configuration: c) { [self] sample, error in
            lock.lock(); defer { pending = false; lock.unlock() }
            guard !closing, quiet() else { return }
            guard let sample, sample.isValid, CMSampleBufferGetImageBuffer(sample) != nil else {
                if missed == 0 { say("window frame unavailable: \(String(describing: error))") }
                missed += 1
                return
            }
            append(sample, still: true)
        }
    }

    // Both kinds of sample carry host-clock presentation times. The caller holds lock.
    func append(_ b: CMSampleBuffer, still: Bool) {
        let t = CMSampleBufferGetPresentationTimeStamp(b)
        guard !closing, t.isNumeric else { return }
        if !firstPTS.isValid {
            firstPTS = t; firstWall = Date().timeIntervalSince1970
            writer.startSession(atSourceTime: t)
            say("recording started (first frame at \(firstWall))")
        }
        if lastPTS.isValid, t <= lastPTS { return }
        if input.isReadyForMoreMediaData, input.append(b) {
            frames += 1; lastPTS = t
            if let image = CMSampleBufferGetImageBuffer(b) { picture.see(image, at: Date().timeIntervalSince1970) }
            if still { stills += 1 } else { lastStream = ProcessInfo.processInfo.systemUptime }
        } else { dropped += 1 }
        if writer.status == .failed { ended?("writer-failed: \(String(describing: writer.error))") }
    }
    func stream(_ s: SCStream, didStopWithError e: Error) { ended?("stream-error: \(e.localizedDescription)") }
    // The end of the writer's session is exclusive. Give the last image one tick on screen.
    var endPTS: CMTime { lastPTS + CMTime(value: 1, timescale: CMTimeScale(fps)) }
    var seconds: Double { lastPTS.isValid ? (endPTS - firstPTS).seconds : 0 }
}

Task {
    do {
        guard let window = try await gameWindow() else { say("no window for pid \(pid)"); exit(3) }
        let filter = SCContentFilter(desktopIndependentWindow: window)
        var shown = liveWindow(window.windowID)?.frame ?? window.frame
        // A window's own film has its own corner as the origin.
        func source(_ f: CGRect) -> CGRect { picture(CGRect(origin: .zero, size: f.size)) }
        say("content \(filter.contentRect) scale \(filter.pointPixelScale) source \(source(shown))")
        let config = configuration(source(shown))
        let frame = [shown.minX, shown.minY, shown.width, shown.height].map { Double($0) }
        if let probe = opts["--probe"] {
            let image = try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: config)
            let data = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])!
            try data.write(to: URL(fileURLWithPath: probe))
            say("probe \(config.width)x\(config.height) of window \(frame)"); exit(0)
        }
        guard let out = opts["--out"] else { say("need --out"); exit(2) }
        try? FileManager.default.removeItem(atPath: out)
        let film = try Film(URL(fileURLWithPath: out), config)
        let stream = SCStream(filter: filter, configuration: config, delegate: film)
        try stream.addStreamOutput(film, type: .screen, sampleHandlerQueue: DispatchQueue(label: "frames", qos: .userInitiated))
        if sound { try stream.addStreamOutput(film, type: .audio, sampleHandlerQueue: DispatchQueue(label: "sound", qos: .userInitiated)) }
        let began = Date().timeIntervalSince1970
        let once = NSLock(); var done = false
        func finish(_ reason: String) {
            once.lock(); if done { once.unlock(); return }; done = true; once.unlock()
            say("stopping: \(reason)")
            stream.stopCapture { _ in
                film.lock.lock(); film.closing = true; let end = film.endPTS; film.lock.unlock()
                film.input.markAsFinished(); film.voice?.markAsFinished()
                if end.isValid { film.writer.endSession(atSourceTime: end) }
                film.writer.finishWriting {
                    let side: [String: Any] = ["first_frame_wall": film.firstWall, "started": began, "stopped": Date().timeIntervalSince1970,
                        "duration_seconds": film.seconds, "frames": film.frames, "dropped": film.dropped, "fps": fps, "bitrate": bitrate,
                        "window_stills": film.stills, "missed_stills": film.missed,
                        "codec": "hevc", "captures_audio": sound, "output_size": [config.width, config.height],
                        "dest_rect": [0, 0, config.width, config.height], "window_frame_pt": frame,
                        "title_bar_cropped_pt": titleBar, "stop_reason": reason, "civ_pid": Int(pid)]
                    if let path = opts["--sidecar"], let d = try? JSONSerialization.data(withJSONObject: side, options: [.prettyPrinted, .sortedKeys]) {
                        try? d.write(to: URL(fileURLWithPath: path)) }
                    say("finished: \(film.frames) frames, \(film.dropped) dropped, \(String(format: "%.1f", film.seconds)) s, writer status \(film.writer.status.rawValue)")
                    exit(film.writer.status == .completed && film.frames > 0 ? 0 : 4)
                }
            }
            DispatchQueue.global().asyncAfter(deadline: .now() + 60) { say("finish timed out"); exit(5) }
        }
        film.ended = { finish($0) }
        for s in [SIGINT, SIGTERM] {
            signal(s, SIG_IGN)
            let src = DispatchSource.makeSignalSource(signal: s, queue: .global())
            src.setEventHandler { finish(s == SIGINT ? "SIGINT" : "SIGTERM") }
            src.resume(); sources.append(src)
        }
        try await stream.startCapture()
        say("window \(frame) -> \(config.width)x\(config.height) @ \(fps) fps HEVC \(bitrate / 1_000_000) Mbps")
        let beat = DispatchSource.makeTimerSource(queue: .global()); beat.schedule(deadline: .now() + 60, repeating: 60)
        beat.setEventHandler {
            let free = (try? FileManager.default.attributesOfFileSystem(forPath: "/")[.systemFreeSize] as? Int) ?? nil
            film.lock.lock()
            say("heartbeat: frames=\(film.frames) dropped=\(film.dropped) dur=\(String(format: "%.0f", film.seconds))s stills=\(film.stills) missed=\(film.missed)")
            film.lock.unlock()
            if let free, free < 20_000_000_000 { finish("low-disk") }
            if kill(pid, 0) != 0 { finish("civ6-exited") }
        }
        beat.resume(); timers.append(beat)
        // The window moved or was resized: the same film goes on, cut to where its picture is now.
        let size = DispatchSource.makeTimerSource(queue: .global()); size.schedule(deadline: .now() + 0.2, repeating: 0.2)
        size.setEventHandler {
            guard let (now, visible) = liveWindow(window.windowID), now.width > 300, now.height > 300 else { return }
            film.checkStream(filter, source(now), onScreen: visible)
            guard now.size != shown.size else { return }
            shown = now
            say("window now \(now)")
            stream.updateConfiguration(configuration(source(now))) { if let e = $0 { say("update failed: \(e)") } }
        }
        size.resume(); timers.append(size)
    } catch { say("error: \(error)"); exit(1) }
}
var sources: [DispatchSourceSignal] = []
var timers: [DispatchSourceTimer] = []
dispatchMain()
