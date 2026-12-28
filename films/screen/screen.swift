// What a take needs from the screen: is anybody there, where is a window, and a film of it.
//
//   screen watch <seconds>              says "quiet" when nobody used the computer for so long, and "somebody" at the
//                                       first key or movement after that
//   screen windows <process>            the windows of a process, as "x y width height"
//   screen record <process> <program> <x> <y> <width> <height> <file>
//                                       films this part of the screen, but only the windows of the process and of the
//                                       program, until its input ends. Says when the first picture was taken.

import AVFoundation
import AppKit
import ScreenCaptureKit

setvbuf(stdout, nil, _IOLBF, 0)
let words = Array(CommandLine.arguments.dropFirst())

/// Seconds since the last key or movement, of the hardware or of another program.
func quiet() -> Double {
  let any = CGEventType(rawValue: ~0)!
  return min(
    CGEventSource.secondsSinceLastEventType(.hidSystemState, eventType: any),
    CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: any))
}

func watch(_ least: Double) {
  while quiet() < least { usleep(500_000) }
  print("quiet")
  let pointer = NSEvent.mouseLocation
  var last = quiet()
  while quiet() >= last, NSEvent.mouseLocation == pointer {
    last = quiet()
    usleep(20_000)
  }
  print("somebody")
}

func windows(_ process: Int) {
  let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
  for window in all where window[kCGWindowOwnerPID as String] as? Int == process {
    let at = CGRect(dictionaryRepresentation: window[kCGWindowBounds as String] as! CFDictionary)!
    if (window[kCGWindowAlpha as String] as? Double ?? 1) > 0 { print(Int(at.minX), Int(at.minY), Int(at.width), Int(at.height)) }
  }
}

func path(_ process: pid_t) -> String {
  var name = [CChar](repeating: 0, count: 4096)
  return proc_pidpath(process, &name, 4096) > 0 ? String(cString: name) : ""
}

final class Film: NSObject, SCStreamOutput {
  let writer: AVAssetWriter
  let input: AVAssetWriterInput
  var last: CMSampleBuffer?

  init(_ file: String, _ width: Int, _ height: Int) throws {
    let url = URL(fileURLWithPath: file)
    try? FileManager.default.removeItem(at: url)
    writer = try AVAssetWriter(url: url, fileType: .mov)
    input = AVAssetWriterInput(
      mediaType: .video,
      outputSettings: [AVVideoCodecKey: AVVideoCodecType.proRes422HQ, AVVideoWidthKey: width, AVVideoHeightKey: height])
    input.expectsMediaDataInRealTime = true
    writer.add(input)
    writer.startWriting()
  }

  func stream(_: SCStream, didOutputSampleBuffer picture: CMSampleBuffer, of _: SCStreamOutputType) {
    let notes = CMSampleBufferGetSampleAttachmentsArray(picture, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]]
    guard notes?.first?[.status] as? Int == SCFrameStatus.complete.rawValue else { return }
    if last == nil {
      let at = picture.presentationTimeStamp
      writer.startSession(atSourceTime: at)
      let ago = (CMClockGetTime(CMClockGetHostTimeClock()) - at).seconds
      print("first", Int((Date().timeIntervalSince1970 - ago) * 1000))
    }
    if input.isReadyForMoreMediaData { input.append(picture) } else { print("missed a picture") }
    last = picture
  }

  func end() async {
    writer.endSession(atSourceTime: CMClockGetTime(CMClockGetHostTimeClock()))
    input.markAsFinished()
    await writer.finishWriting()
  }
}

func record(_ process: pid_t, _ program: String, _ part: CGRect, _ file: String) async throws {
  let program = URL(fileURLWithPath: program).resolvingSymlinksInPath().path
  func isOurs(_ app: SCRunningApplication) -> Bool {
    app.processID == process || path(app.processID).hasSuffix(program)
  }
  /// All others are left out one by one, also those that start later. If only ours were named, macOS would put a sign
  /// on their windows. It leaves out every process with the same name as one of them, such as the editor of the person,
  /// so our windows are named as well.
  func others() async throws -> (SCDisplay, [SCRunningApplication], [SCWindow]) {
    let all = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: false)
    let main = all.displays.first { $0.displayID == CGMainDisplayID() }!
    let ours = all.windows.filter { $0.isOnScreen && $0.owningApplication.map(isOurs) == true }
    return (main, all.applications.filter { !isOurs($0) }, ours)
  }
  var (display, apps, ours) = try await others()
  let look = SCStreamConfiguration()
  look.sourceRect = part
  look.width = Int(part.width) * 2
  look.height = Int(part.height) * 2
  look.minimumFrameInterval = CMTime(value: 1, timescale: 60)
  look.queueDepth = 8
  look.showsCursor = false
  look.pixelFormat = kCVPixelFormatType_32BGRA
  look.colorSpaceName = CGColorSpace.sRGB
  let film = try Film(file, look.width, look.height)
  let stream = SCStream(
    filter: SCContentFilter(display: display, excludingApplications: apps, exceptingWindows: ours),
    configuration: look, delegate: nil)
  try stream.addStreamOutput(film, type: .screen, sampleHandlerQueue: DispatchQueue(label: "film"))
  try await stream.startCapture()
  let person = Task.detached { while readLine() != nil {} }
  var isOver = false
  Task { await person.value; isOver = true }
  while !isOver {
    let (_, now, there) = try await others()
    if Set(now.map(\.processID)) != Set(apps.map(\.processID)) || Set(there.map(\.windowID)) != Set(ours.map(\.windowID)) {
      (apps, ours) = (now, there)
      let filter = SCContentFilter(display: display, excludingApplications: apps, exceptingWindows: ours)
      try await stream.updateContentFilter(filter)
    }
    try await Task.sleep(for: .milliseconds(60))
  }
  try await stream.stopCapture()
  await film.end()
}

switch words.first {
case "watch": watch(Double(words[1])!)
case "windows": windows(Int(words[1])!)
case "record":
  let at = words[3...6].map { Double($0)! }
  let part = CGRect(x: at[0], y: at[1], width: at[2], height: at[3])
  Task { @MainActor in
    do {
      try await record(pid_t(words[1])!, words[2], part, words[7])
      exit(0)
    } catch {
      print("failed", error)
      exit(1)
    }
  }
  RunLoop.main.run()
default: print("watch, windows or record")
}
