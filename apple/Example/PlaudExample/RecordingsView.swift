import Plaud
import SwiftUI

struct RecordingsView: View {
    let model: AppModel
    @State private var notice: Notice?

    var body: some View {
        List {
            recorder
            if model.transferRunning || model.transferProblem != nil {
                Section { TransferStatus(model: model) }
            }
            Section {
                let items = model.recordings.filter { !$0.trashed }
                if items.isEmpty {
                    ContentUnavailableView {
                        Label(t(model.listProblem == nil ? "noRecordings" : "noList"), systemImage: "waveform")
                    } description: {
                        Text(t(model.listProblem ?? (model.connection == .connected ? "noRecordingsHint" : "noRecordingsOffline")))
                    }
                } else {
                    if let problem = model.listProblem {
                        Label(t(problem), systemImage: "exclamationmark.circle")
                            .foregroundStyle(.secondary)
                    }
                    ForEach(items, id: \.sessionId) { recording in
                        NavigationLink {
                            RecordingView(model: model, sessionID: recording.sessionId)
                        } label: {
                            RecordingRow(recording: recording, transfer: model.transfer)
                        }
                        .accessibilityIdentifier("recording-\(recording.sessionId)")
                    }
                }
            }
        }
        .navigationTitle(t("recordings"))
        .refreshable { await reportRefresh() }
        .toolbar {
            #if os(macOS)
            ToolbarItem {
                Button {
                    Task { await reportRefresh() }
                } label: {
                    Label(t("refresh"), systemImage: "arrow.clockwise")
                }
            }
            #endif
            if !model.transferRunning && model.canDownload {
                ToolbarItem(placement: trailingToolbarPlacement) {
                    Button {
                        model.download()
                    } label: {
                        Label(t("downloadAll"), systemImage: "arrow.down.circle")
                    }
                    .accessibilityIdentifier("download-all")
                }
            }
        }
        .alert(item: $notice) { $0.alert }
        .onChange(of: model.status?.phase) { oldPhase, newPhase in
            if let oldPhase, let newPhase, oldPhase != newPhase {
                let key = switch newPhase {
                case "recording": "recording"
                case "paused": "paused"
                default: "recordingStopped"
                }
                AccessibilityNotification.Announcement(t(key)).post()
            }
        }

    }

    private var recorder: some View {
        Section {
            VStack(alignment: .leading, spacing: 6) {
                Text(model.status?.name ?? "Plaud Note Pro")
                    .font(.title3.weight(.semibold))
                    .accessibilityAddTraits(.isHeader)
                LabeledContent(t("connection"), value: t(model.connection.rawValue))
                    .font(.subheadline)
                if model.session.simulated {
                    Label(t(model.isLocal ? "simulated" : "bridgeDevice"), systemImage: "testtube.2")
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
            }
            ConnectionRecovery(model: model)
            if model.connection == .off || model.connection == .waiting {
                Button(t(model.connection == .off ? "connect" : "retry")) { model.connect() }
                    .accessibilityIdentifier("connect")
            }
            if model.connection == .connected, let status = model.status {
                switch status.phase {
                case "recording", "paused":
                    TimelineView(.periodic(from: .now, by: 1)) { timeline in
                        let elapsed = status.phase == "recording" ? max(0, timeline.date.timeIntervalSince(model.sampledAt)) : 0
                        VStack(alignment: .leading, spacing: 4) {
                            Text(clockTime(Double(status.recordedMs) / 1_000 + elapsed))
                                .font(.largeTitle.monospacedDigit().weight(.medium))
                            Label(t(status.phase == "paused" ? "paused" : "recording"),
                                  systemImage: status.phase == "paused" ? "pause.circle" : "record.circle.fill")
                                .foregroundStyle(status.phase == "paused" ? Color.secondary : Color.red)
                        }
                        .accessibilityElement(children: .combine)
                    }
                    if status.phase == "recording" {
                        recordButton("pause", symbol: "pause.fill") { try $0.pauseRecording() }
                    } else {
                        recordButton("resume", symbol: "play.fill") { try $0.resumeRecording() }
                    }
                    recordButton("stop", symbol: "stop.fill", role: .destructive) { try $0.stopRecording() }
                    if status.phase == "recording" {
                        if model.monitoring {
                            if model.monitorPlaying {
                                Label(t("listeningLive"), systemImage: "headphones")
                                    .foregroundStyle(.secondary)
                            } else {
                                ProgressView(t("monitoring"))
                            }
                            Button(t("stopListening")) { model.stopListening() }
                                .disabled(model.monitorStopping)
                                .accessibilityIdentifier("stop-listening")
                        } else {
                            Button {
                                model.listen()
                            } label: {
                                Label(t("monitor"), systemImage: "headphones")
                            }
                            .disabled(model.busy)
                            .accessibilityIdentifier("listen-live")
                            if let problem = model.monitorProblem {
                                Label(t(problem), systemImage: "exclamationmark.circle")
                                    .foregroundStyle(.secondary)
                            }
                        }
                    }
                default:
                    recordButton("record", symbol: "record.circle", role: .destructive) { try $0.startRecording() }
                }
                if model.isLocal {
                    Button {
                        Task {
                            do { try await model.pressRecordButton() }
                            catch { notice = Notice(error: error) }
                        }
                    } label: {
                        Label(t("holdButton"), systemImage: "button.programmable")
                    }
                    .accessibilityIdentifier("simulated-record-button")
                }
            }
        }
    }

    private func recordButton(_ key: String, symbol: String, role: ButtonRole? = nil,
                              operation: @escaping (PlaudClient) throws -> DeviceStatus) -> some View {
        Button(role: role) {
            Task {
                do { try await model.recordingCommand(operation) }
                catch { notice = Notice(error: error) }
            }
        } label: {
            Label(t(key), systemImage: symbol)
        }
        .disabled(model.busy || model.transferStopping)
        .accessibilityIdentifier(key)
    }

    private func reportRefresh() async {
        do { try await model.refresh() }
        catch { notice = Notice(error: error) }
    }
}

struct RecordingRow: View {
    let recording: Recording
    var transfer: Plaud.Progress? = nil

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(recordingTitle(recording))
                .font(.headline)
            Text(recordingTime(recording.sessionId) + " · " + recordingDuration(recording))
                .font(.subheadline)
                .foregroundStyle(.secondary)
            if let transfer, transfer.sessionId == recording.sessionId {
                Text(t("downloading", transferPercent(transfer)))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            } else if recording.onDevice && !recording.downloaded {
                Label(t(recording.partialBytes > 0 ? "resumeDownload" : "onDeviceOnly"), systemImage: "arrow.down.circle")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            } else if recording.downloaded && !recording.trashed && recording.playbackPath == nil {
                Label(t("notPlayable"), systemImage: "exclamationmark.circle")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .combine)
    }
}

struct TransferStatus: View {
    let model: AppModel

    var body: some View {
        if model.transferRunning {
            if let transfer = model.transfer, transfer.total > 0 {
                ProgressView(value: Double(transferPercent(transfer)), total: 100) {
                    Text(t("downloading", transferPercent(transfer)))
                }
            } else {
                ProgressView(t("transferring"))
            }
            Button(t(model.transferStopping ? "stoppingDownload" : "stopDownload")) { model.cancelTransfer() }
                .disabled(model.transferStopping)
                .accessibilityIdentifier("stop-download")
        } else if let transferProblem = model.transferProblem {
            Label(t(transferProblem), systemImage: "arrow.down.circle")
                .foregroundStyle(.secondary)
        }
    }
}

func transferPercent(_ transfer: Plaud.Progress) -> Int {
    guard transfer.total > 0 else { return 0 }
    return min(100, Int(UInt64(transfer.received) * 100 / UInt64(transfer.total)))
}

func recordingDuration(_ recording: Recording) -> String {
    if recording.seconds > 0 { return clockTime(Double(recording.seconds)) }
    return t("about", clockTime(max(1, Double(recording.size) / 1_700)))
}
