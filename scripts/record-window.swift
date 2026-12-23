// Record one window of one process to a movie, and nothing else on the screen.
//
// For record-demo.sh. The glow is drawn by Ghostty on the GPU, so it can only be
// had by capturing what Ghostty shows; and only that window, because whatever
// else is on the screen of whoever runs this is nobody's business.
//
// Usage: swift record-window.swift PID SECONDS OUT.mov
//
// The terminal this runs in needs the Screen Recording permission.

import AVFoundation
import AppKit
import ScreenCaptureKit

func fail(_ why: String) -> Never {
  FileHandle.standardError.write(Data("record-window: \(why)\n".utf8))
  exit(1)
}

/// Wait for something that reports back through a completion handler.
func done(_ start: (@escaping (Error?) -> Void) -> Void) async throws {
  try await withCheckedThrowingContinuation { (waiting: CheckedContinuation<Void, Error>) in
    start { error in
      if let error { waiting.resume(throwing: error) } else { waiting.resume() }
    }
  }
}

final class Recorder: NSObject, SCStreamOutput, SCStreamDelegate {
  let writer: AVAssetWriter
  let input: AVAssetWriterInput
  var started = false

  init(to url: URL, width: Int, height: Int) throws {
    writer = try AVAssetWriter(outputURL: url, fileType: .mov)
    // ProRes, because this is only a stop on the way to the real encoder.
    input = AVAssetWriterInput(
      mediaType: .video,
      outputSettings: [
        AVVideoCodecKey: AVVideoCodecType.proRes4444,
        AVVideoWidthKey: width,
        AVVideoHeightKey: height,
      ])
    input.expectsMediaDataInRealTime = true
    writer.add(input)
    super.init()
    guard writer.startWriting() else { fail("cannot write: \(String(describing: writer.error))") }
  }

  func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
    // Frames where nothing changed arrive without a picture.
    guard sample.isValid, sample.imageBuffer != nil else { return }
    if !started {
      writer.startSession(atSourceTime: sample.presentationTimeStamp)
      started = true
    }
    if input.isReadyForMoreMediaData { input.append(sample) }
  }

  func stream(_ stream: SCStream, didStopWithError error: Error) { fail("stopped: \(error)") }
}

let args = CommandLine.arguments
guard args.count == 4, let pid = pid_t(args[1]), let seconds = Double(args[2]) else {
  fail("usage: record-window.swift PID SECONDS OUT.mov")
}

// Connects to the window server, without which making the filter aborts.
_ = NSApplication.shared

let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
let windows = content.windows.filter { $0.owningApplication?.processID == pid && $0.windowLayer == 0 }
guard let window = windows.max(by: { $0.frame.width < $1.frame.width }) else {
  fail("process \(pid) has no window on the screen")
}

let filter = SCContentFilter(desktopIndependentWindow: window)
let config = SCStreamConfiguration()
// The pixels the display has, and an even number of them for the encoder.
config.width = Int(filter.contentRect.width * CGFloat(filter.pointPixelScale)) / 2 * 2
config.height = Int(filter.contentRect.height * CGFloat(filter.pointPixelScale)) / 2 * 2
config.minimumFrameInterval = CMTime(value: 1, timescale: 60)
config.colorSpaceName = CGColorSpace.sRGB
config.showsCursor = false
config.ignoreShadowsSingleWindow = true

let recorder = try Recorder(to: URL(fileURLWithPath: args[3]), width: config.width, height: config.height)
let queue = DispatchQueue(label: "frames")
let stream = SCStream(filter: filter, configuration: config, delegate: recorder)
try stream.addStreamOutput(recorder, type: .screen, sampleHandlerQueue: queue)
try await done { stream.startCapture(completionHandler: $0) }
try await Task.sleep(nanoseconds: UInt64(seconds * 1e9))
try await done { stream.stopCapture(completionHandler: $0) }
queue.sync {}
guard recorder.started else { fail("no frames; is Screen Recording allowed for this terminal?") }
recorder.input.markAsFinished()
await recorder.writer.finishWriting()
guard recorder.writer.status == .completed else { fail("\(String(describing: recorder.writer.error))") }
print("\(config.width)x\(config.height)")
