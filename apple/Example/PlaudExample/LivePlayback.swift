import AVFoundation
import Foundation
import Plaud

/// Gives the SDK backpressure until each independently playable batch finishes.
final class LivePlaybackListener: LiveAudio, @unchecked Sendable {
    private let condition = NSCondition()
    private let consume: @MainActor @Sendable (Data) async -> Bool
    private var playback: Task<Void, Never>?
    private var result: Bool?
    private var stopped = false

    init(consume: @escaping @MainActor @Sendable (Data) async -> Bool) {
        self.consume = consume
    }

    func play(ogg: Data) -> Bool {
        condition.lock()
        defer { condition.unlock() }
        guard !stopped else { return false }
        result = nil
        playback = Task { [weak self, consume] in
            guard !Task.isCancelled else {
                self?.complete(false)
                return
            }
            let shouldContinue = await consume(ogg)
            self?.complete(shouldContinue)
        }
        while !stopped, result == nil { condition.wait() }
        playback = nil
        return !stopped && result == true
    }

    func stop() {
        condition.lock()
        stopped = true
        let inFlight = playback
        condition.broadcast()
        condition.unlock()
        inFlight?.cancel()
    }

    private func complete(_ keepListening: Bool) {
        condition.lock()
        defer { condition.unlock() }
        result = keepListening
        condition.broadcast()
    }
}

@MainActor
final class LivePlayback {
    private var player: AVAudioPlayer?
    #if os(iOS)
    private var audioSessionActive = false
    #endif

    func play(_ ogg: Data, started: () -> Void) async throws {
        try Task.checkCancellation()
        let preparation = Task.detached(priority: .userInitiated) {
            try OggPlayback.makeCAF(from: ogg)
        }
        let url = try await withTaskCancellationHandler {
            try await preparation.value
        } onCancel: {
            preparation.cancel()
        }
        defer { try? FileManager.default.removeItem(at: url) }

        try Task.checkCancellation()
        let player = try AVAudioPlayer(contentsOf: url)
        self.player = player
        defer {
            player.stop()
            self.player = nil
        }

        #if os(iOS)
        if !audioSessionActive {
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.playback, mode: .spokenAudio)
            try session.setActive(true)
            audioSessionActive = true
        }
        #endif
        guard player.play() else { throw AppProblem("notPlayable") }
        started()
        while player.isPlaying {
            try await Task.sleep(for: .milliseconds(40))
        }
    }

    func stop() {
        player?.stop()
        #if os(iOS)
        if audioSessionActive {
            try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
            audioSessionActive = false
        }
        #endif
    }
}
