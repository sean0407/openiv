// Text to speech for a practice interview: part of the same small program,
// because AVSpeechSynthesizer only calls back on a main run loop, and a voice
// that hangs can be ended without the app.
//
//   openwhy-transcriber --voice
//
// Standard output, first: {"type":"voices","voices":[…]}, what this Mac has.
// Standard input: a JSON object a line, until it is closed:
//   n, to, lang, voice (or none for the Mac's own), rate, pitch, pause, parts
// Standard output for each, with its "n":
//   going  there is more of it (at most twice a second)
//   said   the sound file is at "to"
//   error  "text" says why not
// Nothing is played here.

import AVFoundation
import Foundation

/// Voices that macOS only lists for some programs. They are used where it
/// lets this one have them.
let unlisted = ["com.apple.ttsbundle.gryphon-neural_Shufen_zh-TW_premium"]

final class Mouth: NSObject, AVSpeechSynthesizerDelegate, @unchecked Sendable {
    let synth = AVSpeechSynthesizer()
    /// The sound comes on a thread of its own, the rest on the main one: all
    /// below is only used while holding this. The synthesizer is never called
    /// with it, in case it waits for its own thread.
    let lock = NSRecursiveLock()
    var asked: [[String: Any]] = []
    var parts: [String] = []
    var file: AVAudioFile?
    var frames = 0
    var problem: String?
    var told = Date.distantPast
    /// What is being said. Anything that still comes from an earlier one is
    /// too late: its file may be finished already.
    var current: AVSpeechUtterance?

    override init() {
        super.init()
        synth.delegate = self
    }

    func voices() -> [[String: Any]] {
        let listed = AVSpeechSynthesisVoice.speechVoices()
        let more = unlisted.filter { id in !listed.contains { $0.identifier == id } }.compactMap { AVSpeechSynthesisVoice(identifier: $0) }
        return (listed + more).filter { !$0.voiceTraits.contains(.isPersonalVoice) }.map {
            ["id": $0.identifier, "name": $0.name, "lang": $0.language, "quality": $0.quality.rawValue, "novelty": $0.voiceTraits.contains(.isNoveltyVoice)]
        }
    }

    func ask(_ a: [String: Any]) {
        let first = lock.withLock {
            asked.append(a)
            return asked.count == 1
        }
        if first { begin() }
    }

    func begin() {
        lock.withLock {
            guard let a = asked.first else { return }
            (parts, file, frames, problem, told) = (a["parts"] as? [String] ?? [], nil, 0, nil, .distantPast)
        }
        next()
    }

    /// The next sentence, or the end.
    func next() {
        guard let (u, a) = lock.withLock({ upcoming() }) else { return }
        synth.write(u) { [self] b in
            lock.withLock {
                guard current === u, let b = b as? AVAudioPCMBuffer, b.frameLength > 0 else { return }
                take(b, a)
            }
        }
    }

    func upcoming() -> (AVSpeechUtterance, [String: Any])? {
        guard let a = asked.first else { return nil }
        guard problem == nil, !parts.isEmpty else {
            end(a)
            return nil
        }
        let u = AVSpeechUtterance(string: parts.removeFirst())
        if let id = a["voice"] as? String {
            // Without this check it would be the Mac's own voice.
            guard let v = AVSpeechSynthesisVoice(identifier: id) else {
                problem = "no such voice"
                end(a)
                return nil
            }
            u.voice = v
        } else {
            u.voice = AVSpeechSynthesisVoice(language: a["lang"] as? String)
        }
        u.rate = (a["rate"] as? NSNumber)?.floatValue ?? AVSpeechUtteranceDefaultSpeechRate
        u.pitchMultiplier = (a["pitch"] as? NSNumber)?.floatValue ?? 1
        current = u
        return (u, a)
    }

    func take(_ b: AVAudioPCMBuffer, _ a: [String: Any]) {
        guard problem == nil else { return }
        do {
            if file == nil {
                file = try AVAudioFile(
                    forWriting: URL(fileURLWithPath: a["to"] as? String ?? ""), settings: b.format.settings,
                    commonFormat: b.format.commonFormat, interleaved: b.format.isInterleaved)
            }
            try file!.write(from: b)
            frames += Int(b.frameLength)
        } catch {
            problem = error.localizedDescription
        }
        if Date().timeIntervalSince(told) > 0.5 {
            told = Date()
            emit("going", ["n": a["n"] ?? 0])
        }
    }

    /// A breath between two sentences.
    func breathe(_ secs: Double) {
        guard let f = file, let b = AVAudioPCMBuffer(pcmFormat: f.processingFormat, frameCapacity: AVAudioFrameCount(secs * f.processingFormat.sampleRate)), b.frameCapacity > 0 else { return }
        b.frameLength = b.frameCapacity
        for i in UnsafeMutableAudioBufferListPointer(b.mutableAudioBufferList) { memset(i.mData, 0, Int(i.mDataByteSize)) }
        do { try f.write(from: b) } catch { problem = error.localizedDescription }
    }

    func end(_ a: [String: Any]) {
        // Closed before it is said to be there.
        (file, current) = (nil, nil)
        if problem == nil, frames > 0 {
            emit("said", ["n": a["n"] ?? 0])
        } else {
            emit("error", ["n": a["n"] ?? 0, "text": problem ?? "no sound"])
        }
        asked.removeFirst()
        DispatchQueue.main.async { self.begin() }
    }

    // The end of a sentence is only told here: there is no empty last buffer.
    func speechSynthesizer(_ s: AVSpeechSynthesizer, didFinish u: AVSpeechUtterance) {
        let on = lock.withLock {
            guard current === u else { return false }
            if !parts.isEmpty { breathe((asked.first?["pause"] as? NSNumber)?.doubleValue ?? 0) }
            return true
        }
        if on { next() }
    }

    func speechSynthesizer(_ s: AVSpeechSynthesizer, didCancel u: AVSpeechUtterance) {
        let on = lock.withLock {
            guard current === u else { return false }
            if problem == nil { problem = "cancelled" }
            return true
        }
        if on { next() }
    }
}

func speak() -> Never {
    let mouth = Mouth()
    emit("voices", ["voices": mouth.voices()])
    Thread {
        while let line = readLine() {
            guard let a = try? JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any] else { continue }
            DispatchQueue.main.async { mouth.ask(a) }
        }
        exit(0)
    }.start()
    while true { RunLoop.main.run(until: .distantFuture) }
}
