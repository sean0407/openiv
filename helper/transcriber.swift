// Speech to text for the interview window, on this Mac: Apple's
// SpeechAnalyzer only has a Swift interface, so it runs as a small program of
// its own.
//
//   openwhy-transcriber LOCALE
//   openwhy-transcriber --voice     says a practice's questions: voice.swift
//
// Standard input: mono 32-bit float samples at 48 kHz, until it is closed.
// Standard output: a JSON object a line, with "type":
//   downloading  the language is being fetched from Apple
//   ready        listening
//   partial      text that may still change, "start" and "end" in seconds
//   final        text that won't
//   error        "text" says why it ends

import AVFoundation
import Foundation
import Speech

let lock = NSLock()

func emit(_ type: String, _ more: [String: Any] = [:]) {
    var o = more
    o["type"] = type
    guard var d = try? JSONSerialization.data(withJSONObject: o) else { return }
    d.append(0x0A)
    lock.withLock { FileHandle.standardOutput.write(d) }
}

struct Failure: LocalizedError {
    let errorDescription: String?
}

/// Reads until `count` bytes are there; fewer at the end of the input.
func readFully(_ p: UnsafeMutableRawPointer, _ count: Int) -> Int {
    var got = 0
    while got < count {
        let n = read(0, p + got, count - got)
        if n < 0 && errno == EINTR { continue }
        if n <= 0 { break }
        got += n
    }
    return got
}

/// 48 kHz mono samples from standard input, as the model wants them.
final class Input: @unchecked Sendable {
    let from = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 48000, channels: 1, interleaved: false)!
    let to: AVAudioFormat
    let converter: AVAudioConverter
    let sink: AsyncStream<AnalyzerInput>.Continuation

    init(to: AVAudioFormat, sink: AsyncStream<AnalyzerInput>.Continuation) throws {
        guard let c = AVAudioConverter(from: from, to: to) else { throw Failure(errorDescription: "cannot convert the sound") }
        c.primeMethod = .none
        (self.to, self.converter, self.sink) = (to, c, sink)
    }

    func run() {
        let frames = 4800  // 0.1 s
        while true {
            guard let b = AVAudioPCMBuffer(pcmFormat: from, frameCapacity: AVAudioFrameCount(frames)) else { break }
            let got = readFully(b.floatChannelData![0], frames * 4) / 4
            if got == 0 { break }
            b.frameLength = AVAudioFrameCount(got)
            let room = AVAudioFrameCount(Double(got) * to.sampleRate / from.sampleRate) + 32
            guard let c = AVAudioPCMBuffer(pcmFormat: to, frameCapacity: room) else { break }
            var given = false
            var error: NSError?
            converter.convert(to: c, error: &error) { _, status in
                if given {
                    status.pointee = .noDataNow
                    return nil
                }
                given = true
                status.pointee = .haveData
                return b
            }
            if let error {
                emit("error", ["text": error.localizedDescription])
                exit(1)
            }
            if c.frameLength > 0 { sink.yield(AnalyzerInput(buffer: c)) }
            if got < frames { break }
        }
        sink.finish()
    }
}

func run() async throws {
    let wanted = CommandLine.arguments.dropFirst().first ?? "zh-TW"
    guard SpeechTranscriber.isAvailable else { throw Failure(errorDescription: "this Mac can't turn speech into text by itself") }
    guard let locale = await SpeechTranscriber.supportedLocale(equivalentTo: Locale(identifier: wanted)) else {
        throw Failure(errorDescription: "no speech model for \(wanted)")
    }
    let transcriber = SpeechTranscriber(
        locale: locale, transcriptionOptions: [], reportingOptions: [.volatileResults, .fastResults], attributeOptions: [])
    if let request = try await AssetInventory.assetInstallationRequest(supporting: [transcriber]) {
        emit("downloading")
        try await request.downloadAndInstall()
    }
    guard let pcm = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [transcriber]) else {
        throw Failure(errorDescription: "the speech model takes no sound")
    }
    let analyzer = SpeechAnalyzer(modules: [transcriber])
    let (stream, sink) = AsyncStream<AnalyzerInput>.makeStream()
    let results = Task {
        do {
            for try await r in transcriber.results {
                let text = String(r.text.characters)
                emit(r.isFinal ? "final" : "partial", ["text": text, "start": r.range.start.seconds, "end": r.range.end.seconds])
            }
        } catch {
            // At once: the input may go on for an hour.
            emit("error", ["text": error.localizedDescription])
            exit(1)
        }
    }
    try await analyzer.start(inputSequence: stream)
    let input = try Input(to: pcm, sink: sink)
    emit("ready")
    // Blocking reads: a thread of its own.
    await withCheckedContinuation { (done: CheckedContinuation<Void, Never>) in
        Thread {
            input.run()
            done.resume()
        }.start()
    }
    try await analyzer.finalizeAndFinishThroughEndOfInput()
    await results.value
}

@main struct Transcriber {
    static func main() {
        // The app went away: end quietly instead of raising an exception.
        signal(SIGPIPE, SIG_DFL)
        if CommandLine.arguments.dropFirst().first == "--voice" { speak() }
        Task {
            do {
                try await run()
                exit(0)
            } catch {
                emit("error", ["text": error.localizedDescription])
                exit(1)
            }
        }
        dispatchMain()
    }
}
