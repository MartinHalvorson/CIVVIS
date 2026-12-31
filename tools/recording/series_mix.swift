// series-mix PLAN.json: pieces of a game's film, each with its side panels, as one 3840x2160 video.
//
// PLAN is {"out", "fps", "mbps", "pieces"}. A piece plays `film` from second `from` to second `to`,
// or holds the picture `still` for `to - from` seconds. The game goes into the upper left 2560x1440;
// the rest is the piece's newest panel: `panels` lists [second, picture] on the film's own clock.
// A still with no panels is a full-screen card. A panel's third value of true makes room
// for the order log. An optional seek reads an earlier held image.
// The film has a frame only where the screen changed, so a tick with nothing new is left out too.
//
// Built and run by series_video.py: swiftc -swift-version 5 -O series_mix.swift -o series-mix
import AVFoundation
import CoreImage
import Metal
import VideoToolbox
import Vision

struct Piece: Decodable { let film: String?; let still: String?; let from: Double; let to: Double; let seek: Double?; let panels: [Panel] }
struct Panel: Decodable {
    let at: Double, picture: String
    let orders: Bool
    init(from decoder: Decoder) throws {
        var row = try decoder.unkeyedContainer()
        at = try row.decode(Double.self); picture = try row.decode(String.self)
        orders = row.isAtEnd ? false : try row.decode(Bool.self)
    }
}
struct Plan: Decodable { let out: String; let fps: Int32; let mbps: Double; let pieces: [Piece]; let oneCopy: Bool? }

setbuf(stdout, nil)
func fail(_ s: String) -> Never { FileHandle.standardError.write((s + "\n").data(using: .utf8)!); exit(1) }

// On a different Space the recorder can receive the very same picture with
// new timestamps. Game 11 of Series 5 had 1,970 copies of Ottawa during 152
// orders. First compare independent keyframes. Only when they repeat over
// play do we decode the intervening pictures, so a brief move between two
// identical waiting screens still counts as a live picture.
final class RepeatedPicture {
    var spans = [[Double]]()
    private var reference = [UInt8]()
    private var start = 0.0, last = 0.0
    private var count = 0
    private let keys: Bool
    init(keys: Bool) { self.keys = keys }

    func finish() {
        if count >= 3 && last - start >= (keys ? 2 : 5) { spans.append([start, last]) }
        count = 0
    }

    func see(_ image: CVPixelBuffer, at: Double) {
        CVPixelBufferLockBaseAddress(image, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(image, .readOnly) }
        guard let plane = CVPixelBufferGetBaseAddressOfPlane(image, 0) else { fail("no picture to check") }
        let pixels = plane.assumingMemoryBound(to: UInt8.self)
        let pitch = CVPixelBufferGetBytesPerRowOfPlane(image, 0)
        let w = CVPixelBufferGetWidthOfPlane(image, 0), h = CVPixelBufferGetHeightOfPlane(image, 0)
        var grid = [UInt8]()
        grid.reserveCapacity(20000)
        for y in stride(from: h / 16, to: h * 15 / 16, by: max(1, h / 108)) {
            for x in stride(from: w / 32, to: w * 31 / 32, by: max(1, w / 192)) {
                grid.append(pixels[y * pitch + x])
            }
        }
        // Allow compression noise. Compare to the first picture of the run
        // rather than its neighbour so even a slow pan breaks the run.
        if count > 0 && (grid.count != reference.count || at - last > (keys ? 4 : 0.75)) { finish() }
        if count > 0 {
            var changed = 0
            for i in grid.indices where abs(Int(grid[i]) - Int(reference[i])) > 10 {
                changed += 1
                if changed * 1000 > grid.count { finish(); break }
            }
        }
        if count == 0 { reference = grid; start = at }
        count += 1
        last = at
    }
}

func frozenPictures(_ asset: AVAsset, _ track: AVAssetTrack, until: Double, orders: [Double]) throws -> [[Double]] {
    guard let cursor = track.makeSampleCursorAtFirstSampleInDecodeOrder() else { fail("cannot find the first picture") }
    let generator = AVSampleBufferGenerator(asset: asset, timebase: nil)
    let settings = [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange]
    var decoder: VTDecompressionSession?
    defer { if let decoder { VTDecompressionSessionInvalidate(decoder) } }
    let keys = RepeatedPicture(keys: true)
    repeat {
        guard cursor.currentSampleSyncInfo.sampleIsFullSync.boolValue else { continue }
        let at = cursor.presentationTimeStamp.seconds
        if at > until { break }
        try autoreleasepool {
            let sample = try generator.makeSampleBuffer(for: AVSampleBufferRequest(start: cursor))
            guard let format = sample.formatDescription else { fail("cannot read keyframe format") }
            if decoder == nil {
                let rc = VTDecompressionSessionCreate(allocator: kCFAllocatorDefault, formatDescription: format,
                    decoderSpecification: nil, imageBufferAttributes: settings as CFDictionary,
                    outputCallback: nil, decompressionSessionOut: &decoder)
                guard rc == noErr else { fail("cannot start keyframe decoder \(rc)") }
            }
            let rc = VTDecompressionSessionDecodeFrame(decoder!, sampleBuffer: sample, flags: [], infoFlagsOut: nil) {
                status, _, image, _, _ in
                guard status == noErr, let image else { fail("cannot read keyframe \(status)") }
                keys.see(image, at: at)
            }
            guard rc == noErr else { fail("cannot decode keyframe \(rc)") }
        }
    } while cursor.stepInDecodeOrder(byCount: 1) == 1
    keys.finish()
    // The game recorder writes a keyframe at least every two seconds.
    // Include both edges and read overlapping candidates only once.
    var windows = [[Double]]()
    for span in keys.spans {
        let a = max(0, span[0] - 2.5), b = min(until, span[1] + 2.5)
        guard orders.contains(where: { a <= $0 && $0 < b }) else { continue }
        if let previous = windows.last, previous[1] >= a {
            windows[windows.count - 1][1] = b
        } else { windows.append([a, b]) }
    }
    let all = RepeatedPicture(keys: false)
    for span in windows {
        let reader = try AVAssetReader(asset: asset)
        reader.timeRange = CMTimeRange(start: CMTime(seconds: span[0], preferredTimescale: 60000),
                                       end: CMTime(seconds: span[1], preferredTimescale: 60000))
        let output = AVAssetReaderTrackOutput(track: track, outputSettings: settings)
        output.alwaysCopiesSampleData = false
        reader.add(output)
        guard reader.startReading() else { fail("cannot check repeated pictures") }
        while let sample = output.copyNextSampleBuffer() {
            guard let image = sample.imageBuffer else { fail("cannot read picture during a camera hold") }
            all.see(image, at: sample.presentationTimeStamp.seconds)
        }
        guard reader.status == .completed else { fail("picture check failed: \(String(describing: reader.error))") }
        all.finish()
    }
    return all.spans.filter { span in orders.contains(where: { span[0] <= $0 && $0 < span[1] }) }
}

if CommandLine.arguments.count == 4, CommandLine.arguments[1] == "--frozen", let until = Double(CommandLine.arguments[3]) {
    let asset = AVURLAsset(url: URL(fileURLWithPath: CommandLine.arguments[2]))
    Task {
        do {
            let orders = try JSONDecoder().decode([Double].self, from: FileHandle.standardInput.readDataToEndOfFile())
            guard let track = try await asset.loadTracks(withMediaType: .video).first else { fail("no film to check") }
            let frozen = try frozenPictures(asset, track, until: until, orders: orders)
            FileHandle.standardOutput.write(try JSONEncoder().encode(frozen))
            exit(0)
        } catch { fail("checking repeated pictures: \(error)") }
    }
    dispatchMain()
}

// A healthy file can have minutes of play with only a handful of pictures. Read the
// presentation timestamps without decoding the movie, before the panels are drawn.
if CommandLine.arguments.count == 4, CommandLine.arguments[1] == "--gaps", let until = Double(CommandLine.arguments[3]) {
    let asset = AVURLAsset(url: URL(fileURLWithPath: CommandLine.arguments[2]))
    Task {
        guard let track = try? await asset.loadTracks(withMediaType: .video).first,
              let cursor = track.makeSampleCursor(presentationTimeStamp: .zero) else { fail("cannot read the film's timestamps") }
        var gaps = [[Double]]()
        // A half-second step cannot skip a 750 ms hole. If it lands inside a held
        // picture the cursor can stay put, so then advance by exactly one sample.
        while cursor.presentationTimeStamp.seconds < until {
            let last = cursor.presentationTimeStamp.seconds
            if cursor.step(byPresentationTime: CMTime(value: 1, timescale: 2), wasPinned: nil).seconds <= 0,
               cursor.stepInPresentationOrder(byCount: 1) != 1 { break }
            let now = cursor.presentationTimeStamp.seconds
            if now - last >= 0.75 {
                let previous = cursor.copy() as! AVSampleCursor
                guard previous.stepInPresentationOrder(byCount: -1) == -1 else { fail("cannot find the preceding frame") }
                let before = previous.presentationTimeStamp.seconds
                if now - before >= 0.75 { gaps.append([before, now]) }
            }
        }
        guard let result = try? JSONEncoder().encode(gaps) else { fail("invalid presentation time") }
        FileHandle.standardOutput.write(result)
        exit(0)
    }
    dispatchMain()
}
// The host can finish a move during the handover. Only a positive reading of
// the actual cover at that time lets the editor drop the picture.
func waiting(_ picture: CGImage) -> Bool {
    let w = CGFloat(picture.width), h = CGFloat(picture.height)
    guard let center = picture.cropping(to: CGRect(x: 0.38*w, y: 0.42*h, width: 0.24*w, height: 0.16*h)) else { return false }
    let request = VNRecognizeTextRequest()
    request.recognitionLevel = .fast
    request.recognitionLanguages = ["en-US"]
    request.usesLanguageCorrection = true
    request.minimumTextHeight = 0.08
    do {
        try VNImageRequestHandler(cgImage: center, options: [:]).perform([request])
    } catch { return false }
    return request.results?.contains { line in
        guard let text = line.topCandidates(1).first else { return false }
        return text.string.lowercased().filter(\.isLetter) == "pleasewait"
    } == true
}

if CommandLine.arguments.count == 3, CommandLine.arguments[1] == "--waiting" {
    let asset = AVURLAsset(url: URL(fileURLWithPath: CommandLine.arguments[2]), options: [AVURLAssetPreferPreciseDurationAndTimingKey: true])
    let frames = AVAssetImageGenerator(asset: asset)
    frames.requestedTimeToleranceBefore = .zero
    frames.requestedTimeToleranceAfter = .zero
    let times = try JSONDecoder().decode([Double].self, from: FileHandle.standardInput.readDataToEndOfFile())
    Task {
        var covered: [Bool] = []
        for t in times {
            let time = CMTime(seconds: t, preferredTimescale: 60000)
            guard let (picture, actual) = try? await frames.image(at: time),
                  t - actual.seconds >= -0.001, t - actual.seconds < 0.75 else {
                covered.append(false)
                continue
            }
            covered.append(autoreleasepool { waiting(picture) })
        }
        guard let result = try? JSONEncoder().encode(covered) else { fail("invalid handover result") }
        FileHandle.standardOutput.write(result)
        exit(0)
    }
    dispatchMain()
}

guard CommandLine.arguments.count == 2, let text = FileManager.default.contents(atPath: CommandLine.arguments[1]) else { fail("usage: series-mix PLAN.json") }
let plan: Plan
do { plan = try JSONDecoder().decode(Plan.self, from: text) } catch { fail("the plan does not read: \(error)") }
let W = 3840, H = 2160, HOLE = (width: 2560, height: 1440)

let gpu = MTLCreateSystemDefaultDevice()!, queue = gpu.makeCommandQueue()!
let source = """
#include <metal_stdlib>
using namespace metal;
// Each output pixel covers 1.5 x 1.5 pixels of the film: four linear taps.
kernel void mix_plane(texture2d<float, access::sample> game [[texture(0)]], texture2d<float, access::read> panel [[texture(1)]],
                      texture2d<float, access::write> out [[texture(2)]], constant float2 &hole [[buffer(0)]], uint2 at [[thread_position_in_grid]]) {
    if (at.x >= out.get_width() || at.y >= out.get_height()) return;
    if (float(at.x) < hole.x && float(at.y) < hole.y) {
        constexpr sampler s(filter::linear, address::clamp_to_edge);
        float2 uv = (float2(at) + 0.5) / hole, d = 0.375 / float2(game.get_width(), game.get_height());
        out.write((game.sample(s, uv + float2(-d.x, -d.y)) + game.sample(s, uv + float2(d.x, -d.y)) + game.sample(s, uv + float2(-d.x, d.y)) + game.sample(s, uv + d)) * 0.25, at);
    } else { out.write(panel.read(at), at); }
}
"""
let mix = try! gpu.makeComputePipelineState(function: gpu.makeLibrary(source: source, options: nil).makeFunction(name: "mix_plane")!)
var cache: CVMetalTextureCache!
CVMetalTextureCacheCreate(nil, nil, gpu, nil, &cache)
func plane(_ buffer: CVPixelBuffer, _ i: Int) -> CVMetalTexture {
    var texture: CVMetalTexture?
    CVMetalTextureCacheCreateTextureFromImage(nil, cache, buffer, nil, i == 0 ? .r8Unorm : .rg8Unorm,
                                              CVPixelBufferGetWidthOfPlane(buffer, i), CVPixelBufferGetHeightOfPlane(buffer, i), i, &texture)
    guard let made = texture else { fail("no texture") }
    return made
}

let format = kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
let attrs: [String: Any] = [kCVPixelBufferPixelFormatTypeKey as String: format, kCVPixelBufferWidthKey as String: W, kCVPixelBufferHeightKey as String: H,
                            kCVPixelBufferMetalCompatibilityKey as String: true, kCVPixelBufferIOSurfacePropertiesKey as String: [:] as [String: Any]]
let plain = CIContext(mtlDevice: gpu, options: [.workingColorSpace: NSNull(), .cacheIntermediates: false])
/// A picture file as a whole frame, fitted into it on black.
func picture(_ path: String) -> CVPixelBuffer {
    guard let image = CIImage(contentsOf: URL(fileURLWithPath: path), options: [.colorSpace: NSNull()]) else { fail("no picture \(path)") }
    let frame = CGRect(x: 0, y: 0, width: W, height: H), scale = min(CGFloat(W) / image.extent.width, CGFloat(H) / image.extent.height)
    let fitted = image.transformed(by: CGAffineTransform(scaleX: scale, y: scale))
        .transformed(by: CGAffineTransform(translationX: (CGFloat(W) - image.extent.width * scale) / 2, y: (CGFloat(H) - image.extent.height * scale) / 2))
    var buffer: CVPixelBuffer?
    CVPixelBufferCreate(nil, W, H, format, attrs as CFDictionary, &buffer)
    CVBufferSetAttachment(buffer!, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate)
    plain.render(fitted.composited(over: CIImage(color: .black).cropped(to: frame)), to: buffer!, bounds: frame, colorSpace: nil)
    return buffer!
}

let out = URL(fileURLWithPath: plan.out)
try? FileManager.default.removeItem(at: out)
let writer = try! AVAssetWriter(url: out, fileType: .mp4)
let sink = AVAssetWriterInput(mediaType: .video, outputSettings: [AVVideoCodecKey: AVVideoCodecType.hevc, AVVideoWidthKey: W, AVVideoHeightKey: H,
    AVVideoColorPropertiesKey: [AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2, AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2,
                                AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2],
    AVVideoCompressionPropertiesKey: [AVVideoAverageBitRateKey: plan.mbps * 1e6, AVVideoExpectedSourceFrameRateKey: plan.fps, AVVideoMaxKeyFrameIntervalDurationKey: 2,
                                      AVVideoProfileLevelKey: kVTProfileLevel_HEVC_Main_AutoLevel as String, AVVideoAllowFrameReorderingKey: true] as [String: Any]])
sink.expectsMediaDataInRealTime = false
sink.mediaTimeScale = 60000
writer.movieTimeScale = 60000
// When space is tight series_video.py puts the index first in the same scratch file.
writer.shouldOptimizeForNetworkUse = plan.oneCopy != true
let adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: sink, sourcePixelBufferAttributes: attrs)
writer.add(sink)
guard writer.startWriting() else { fail("cannot write: \(String(describing: writer.error))") }
writer.startSession(atSourceTime: .zero)

let inflight = DispatchSemaphore(value: 6), order = DispatchQueue(label: "append"), began = Date()
var frames = 0
func submit(_ game: CVPixelBuffer, _ back: CVPixelBuffer, _ tick: Int64, orders: Bool, fullScreen: Bool = false) {
    inflight.wait()
    var made: CVPixelBuffer?
    while adaptor.pixelBufferPool == nil { usleep(1000) }
    CVPixelBufferPoolCreatePixelBuffer(nil, adaptor.pixelBufferPool!, &made)
    guard let canvas = made else { fail("no buffer") }
    let work = queue.makeCommandBuffer()!, pass = work.makeComputeCommandEncoder()!
    pass.setComputePipelineState(mix)
    var held: [Any] = [game, back]
    for i in 0..<2 {
        let textures = [plane(game, i), plane(back, i), plane(canvas, i)]
        held += textures as [Any]
        for (n, texture) in textures.enumerated() { pass.setTexture(CVMetalTextureGetTexture(texture)!, index: n) }
        // During a gap, the page keeps the upper left 640 × 360 points for the last camera image.
        let shift = i + (orders ? 1 : 0)
        var hole = fullScreen ? SIMD2<Float>.zero : SIMD2<Float>(Float(HOLE.width >> shift), Float(HOLE.height >> shift))
        pass.setBytes(&hole, length: 8, index: 0)
        let w = mix.threadExecutionWidth, h = mix.maxTotalThreadsPerThreadgroup / w
        pass.dispatchThreadgroups(MTLSize(width: (W >> i) / w + 1, height: (H >> i) / h + 1, depth: 1), threadsPerThreadgroup: MTLSize(width: w, height: h, depth: 1))
    }
    pass.endEncoding()
    work.commit()
    order.async {
        work.waitUntilCompleted()
        held = []
        guard work.status == .completed else { fail("GPU: \(String(describing: work.error))") }
        while !sink.isReadyForMoreMediaData {
            guard writer.status == .writing else { fail("writer: \(String(describing: writer.error))") }
            usleep(500)
        }
        guard adaptor.append(canvas, withPresentationTime: CMTime(value: tick, timescale: plan.fps)) else { fail("frame \(tick): \(String(describing: writer.error))") }
        inflight.signal()
    }
    frames += 1
    if frames % 600 == 0 { CVMetalTextureCacheFlush(cache, 0) }
}

/// A film's frames from a moment on, one at a time. Hours into a film the decoder can stop ("Cannot Decode", 2026-12-30): the film
/// is opened again just behind the last frame, and a second that will not play is stepped over with the picture before it held.
final class Frames {
    let path: String, to: Double
    var reader: AVAssetReader!, output: AVAssetReaderTrackOutput!, last: Double, start: Double
    init(_ path: String, from: Double, to: Double) {
        self.path = path; self.to = to; last = -1; start = max(0, from)
        open()
    }
    func open() {
        let asset = AVURLAsset(url: URL(fileURLWithPath: path), options: [AVURLAssetPreferPreciseDurationAndTimingKey: true])
        let ready = DispatchSemaphore(value: 0)
        var found: AVAssetTrack?
        Task { found = try? await asset.loadTracks(withMediaType: .video).first; ready.signal() }
        ready.wait()
        guard let track = found, let made = try? AVAssetReader(asset: asset) else { fail("no video in \(path)") }
        reader = made
        output = AVAssetReaderTrackOutput(track: track, outputSettings: [kCVPixelBufferPixelFormatTypeKey as String: format, kCVPixelBufferMetalCompatibilityKey as String: true])
        output.alwaysCopiesSampleData = false
        reader.add(output)
        reader.timeRange = CMTimeRange(start: CMTime(seconds: start, preferredTimescale: 60000), end: CMTime(seconds: to, preferredTimescale: 60000))
        guard reader.startReading() else { fail("cannot read \(path): \(String(describing: reader.error))") }
    }
    func next() -> (Double, CVPixelBuffer)? {
        while true {
            while let sample = output.copyNextSampleBuffer() {
                let at = CMSampleBufferGetPresentationTimeStamp(sample).seconds
                if at > last, let image = CMSampleBufferGetImageBuffer(sample) { last = at; return (at, image) }
            }
            if reader.status == .completed { return nil }
            let again = last > start ? last : start + 1              // no frame since it was opened here: step over a second
            FileHandle.standardError.write(String(format: "%@ stopped at %.2f s, opened again at %.2f s: %@\n", path, max(last, start), again,
                                                  String(describing: reader.error)).data(using: .utf8)!)
            reopened += 1
            guard reopened <= 60 else { fail("the film breaks too often") }
            if again >= to { return nil }
            start = again
            open()
        }
    }
}
var reopened = 0

let fps = Double(plan.fps), LEAD = 5.0, REPEAT = Int64(plan.fps) / 2
var base: Int64 = 0
for (number, piece) in plan.pieces.enumerated() {
    let ticks = Int64(((piece.to - piece.from) * fps).rounded())
    guard ticks > 0 else { fail("piece \(number) is empty") }
    if let path = piece.still, piece.panels.isEmpty {
        let card = picture(path)
        for tick in stride(from: Int64(0), to: ticks, by: Int(REPEAT)) {
            submit(card, card, base + tick, orders: false, fullScreen: true)
        }
        base += ticks
        continue
    }
    guard !piece.panels.isEmpty else { fail("piece \(number) has no panels") }
    var game: CVPixelBuffer?, frames: Frames?, ahead: (Double, CVPixelBuffer)?
    if let still = piece.still { game = picture(still) } else {
        // The picture on show at `from` may be older than it.
        frames = Frames(piece.film!, from: piece.seek ?? (piece.from - LEAD), to: piece.to)
        ahead = frames!.next()
        game = ahead?.1
    }
    var shown = -1, back: CVPixelBuffer?, last: Int64 = -REPEAT
    for tick in 0..<ticks {
        autoreleasepool {
            let now = piece.from + Double(tick) / fps
            var fresh = tick == 0
            while let (at, image) = ahead, at <= now + 0.5 / fps { game = image; ahead = frames!.next(); fresh = true }
            var k = max(shown, 0)
            while k + 1 < piece.panels.count && piece.panels[k + 1].at <= now { k += 1 }
            if k != shown { back = picture(piece.panels[k].picture); shown = k; fresh = true }
            guard fresh || tick - last >= REPEAT else { return }
            guard let image = game else { fail("piece \(number) has no picture") }
            submit(image, back!, base + tick, orders: piece.panels[k].orders)
            last = tick
        }
    }
    base += ticks
    if number % 25 == 0 || number == plan.pieces.count - 1 {
        print(String(format: "piece %d of %d, %.0f s of video, %.0f s taken", number + 1, plan.pieces.count, Double(base) / fps, Date().timeIntervalSince(began)))
    }
}
order.sync {}
sink.markAsFinished()
writer.endSession(atSourceTime: CMTime(value: base, timescale: plan.fps))
let done = DispatchSemaphore(value: 0)
writer.finishWriting { done.signal() }
done.wait()
guard writer.status == .completed else { fail("writer: \(String(describing: writer.error))") }
print(String(format: "{\"frames\": %d, \"seconds\": %.3f, \"took\": %.1f}", frames, Double(base) / fps, Date().timeIntervalSince(began)))
