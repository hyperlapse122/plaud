import AVFoundation
import SwiftUI

struct AudioPlaybackView: View {
    let path: String

    @State private var player: AVAudioPlayer?
    @State private var temporaryFile: URL?
    @State private var position: TimeInterval = 0
    @State private var playing = false
    @State private var scrubbing = false
    @State private var rate: Float = 1
    @State private var failed = false

    var body: some View {
        // Keep a single row mounted when preparation replaces the progress view.
        // Section modifiers otherwise start and tear down the player for each row.
        VStack(alignment: .leading, spacing: 12) {
            if let player {
                VStack(alignment: .leading, spacing: 10) {
                    Slider(value: Binding(get: { position }, set: { position = $0 }),
                           in: 0...max(0.01, player.duration), onEditingChanged: seekEdited)
                        .accessibilityLabel(t("position"))
                        .accessibilityValue(clockTime(position))
                        .accessibilityAdjustableAction { direction in
                            switch direction {
                            case .increment: jump(by: 5)
                            case .decrement: jump(by: -5)
                            @unknown default: break
                            }
                        }
                    HStack {
                        Text(clockTime(position))
                        Spacer()
                        Text(clockTime(player.duration))
                    }
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
                    .accessibilityHidden(true)
                }

                HStack {
                    playbackButton("back15", symbol: "gobackward.15") { jump(by: -15) }
                    Spacer()
                    playbackButton(playing ? "pause" : "play", symbol: playing ? "pause.fill" : "play.fill", togglePlayback)
                    Spacer()
                    playbackButton("forward15", symbol: "goforward.15") { jump(by: 15) }
                }
                .buttonStyle(.borderless)
                Picker(t("speed"), selection: $rate) {
                    ForEach([Float(0.75), 1, 1.25, 1.5, 2], id: \.self) { value in
                        Text(value.formatted() + "×").tag(value)
                    }
                }
                .pickerStyle(.menu)
                .onChange(of: rate) { _, value in player.rate = value }
            } else if failed {
                Label(t("notPlayable"), systemImage: "exclamationmark.circle")
                    .foregroundStyle(.secondary)
            } else {
                ProgressView(t("preparingPlayback"))
            }
        }
        .task(id: path) { await prepare() }
        .task(id: playing) {
            guard playing else { return }
            while let player, !Task.isCancelled {
                if !player.isPlaying {
                    endPlayback()
                    return
                }
                if !scrubbing { position = player.currentTime }
                do { try await Task.sleep(for: .milliseconds(200)) } catch { return }
            }
        }
        .onDisappear { releasePlayer() }
    }

    private func playbackButton(_ key: String, symbol: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.title2)
                .frame(minWidth: 44, minHeight: 44)
        }
        .accessibilityLabel(t(key))
        .accessibilityIdentifier("playback-\(key)")
    }

    @MainActor
    private func prepare() async {
        releasePlayer()
        failed = false
        do {
            let original = URL(fileURLWithPath: path)
            if let native = try? AVAudioPlayer(contentsOf: original) {
                player = native
            } else {
                let worker = Task.detached(priority: .userInitiated) {
                    let ogg = try Data(contentsOf: original, options: [.mappedIfSafe])
                    return try OggPlayback.makeCAF(from: ogg)
                }
                let file = try await withTaskCancellationHandler {
                    try await worker.value
                } onCancel: {
                    worker.cancel()
                }
                if Task.isCancelled {
                    try? FileManager.default.removeItem(at: file)
                    return
                }
                temporaryFile = file
                player = try AVAudioPlayer(contentsOf: file)
            }
            player?.enableRate = true
            player?.rate = rate
        } catch is CancellationError {
            return
        } catch {
            releasePlayer()
            failed = true
        }
    }

    private func togglePlayback() {
        guard let player else { return }
        if playing {
            player.pause()
            playing = false
            position = player.currentTime
            #if os(iOS)
            try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
            #endif
            return
        }
        do {
            #if os(iOS)
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.playback, mode: .spokenAudio)
            try session.setActive(true)
            #endif
            if position >= player.duration { position = 0 }
            player.currentTime = position
            guard player.play() else { throw AppProblem("notPlayable") }
            playing = true
        } catch {
            releasePlayer()
            failed = true
        }
    }

    private func seekEdited(_ editing: Bool) {
        scrubbing = editing
        if !editing { player?.currentTime = position }
    }

    private func jump(by interval: TimeInterval) {
        guard let player else { return }
        position = min(player.duration, max(0, position + interval))
        player.currentTime = position
    }

    private func endPlayback() {
        guard playing else { return }
        position = player?.currentTime ?? 0
        playing = false
        #if os(iOS)
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        #endif
    }

    private func releasePlayer() {
        player?.stop()
        endPlayback()
        player = nil
        if let temporaryFile { try? FileManager.default.removeItem(at: temporaryFile) }
        temporaryFile = nil
        position = 0
    }
}
