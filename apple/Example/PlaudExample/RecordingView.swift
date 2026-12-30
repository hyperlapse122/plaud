import Plaud
import SwiftUI

struct RecordingView: View {
    let model: AppModel
    let sessionID: UInt32
    @Environment(\.dismiss) private var dismiss
    @State private var notice: Notice?
    @State private var rename: RenameTarget?

    private var recording: Recording? {
        model.recordings.first { $0.sessionId == sessionID && !$0.trashed }
    }

    var body: some View {
        Group {
            if let item = recording {
                Form {
                    if let path = item.playbackPath {
                        Section { AudioPlaybackView(path: path) }
                    } else if item.downloaded {
                        Label(t("notPlayable"), systemImage: "exclamationmark.circle")
                            .foregroundStyle(.secondary)
                    }

                    if item.onDevice && (!item.downloaded || item.playbackPath == nil) {
                        Section {
                            Button {
                                model.download(sessionID)
                            } label: {
                                Label(t(item.partialBytes == 0 ? "downloadOne" : "resumeDownload"), systemImage: "arrow.down.circle")
                            }
                            .disabled(model.connection != .connected || !model.isIdle || model.transferRunning)
                            .accessibilityIdentifier("download-recording")
                            if model.transferRunning || model.transferProblem != nil { TransferStatus(model: model) }
                        } footer: {
                            if model.connection != .connected { Text(t("disconnected")) }
                            else if !model.isIdle { Text(t("downloadAfterRecording")) }
                        }
                    }

                    Section {
                        LabeledContent(t("recorded"), value: recordingDate(sessionID) + " · " + recordingTime(sessionID))
                        LabeledContent(t("length"), value: recordingDuration(item))
                        LabeledContent(t("size"), value: fileSize(UInt64(item.size)))
                        LabeledContent(t("copies"), value: t(item.downloaded ? (item.onDevice ? "copyBoth" : "copyPhone") : "copyDevice"))
                    }

                    if item.downloaded {
                        Section {
                            Button {
                                rename = .recording(id: sessionID, title: item.title)
                            } label: {
                                Label(t("rename"), systemImage: "pencil")
                            }
                            .disabled(model.busy || model.transferRunning)

                            if let path = item.playbackPath {
                                ShareLink(item: URL(fileURLWithPath: path), preview: SharePreview(recordingTitle(item), image: Image(systemName: "waveform"))) {
                                    Label(t("share"), systemImage: "square.and.arrow.up")
                                }
                            }

                            Button(role: .destructive) {
                                run {
                                    try await model.updateLibrary { try $0.trash(sessionId: sessionID) }
                                    dismiss()
                                }
                            } label: {
                                Label(t("moveToTrash"), systemImage: "trash")
                            }
                            .disabled(model.busy || model.transferRunning)
                        }
                    }

                    if item.onDevice {
                        Section {
                            Button(role: .destructive) {
                                prepareDeletion(item)
                            } label: {
                                Label(t("deleteFromDevice"), systemImage: "minus.circle")
                            }
                            .disabled(model.connection != .connected || !model.isIdle || model.busy || model.transferRunning)
                            .accessibilityIdentifier("delete-from-device")
                        } footer: {
                            if model.connection != .connected { Text(t("disconnected")) }
                            else if !model.isIdle { Text(t("recordingActive")) }
                        }
                    }
                }
                .navigationTitle(recordingTitle(item))
            } else {
                ContentUnavailableView(t("goneTitle"), systemImage: "waveform.slash")
                    .navigationTitle(t("recordingTitle"))
            }
        }
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
        .alert(item: $notice) { $0.alert }
        .sheet(item: $rename) { target in RenameView(model: model, target: target) }
    }

    private func prepareDeletion(_ item: Recording) {
        run {
            let verified = try await model.verifiedCopies().contains(item.sessionId)
            let warning = verified ? "deleteWithCopy" : (item.downloaded ? "deleteUnplayable" : "deleteWithoutCopy")
            notice = Notice(t("deleteFromDeviceTitle"), message: t(warning), accept: t("delete"), destructive: true) {
                run {
                    try await model.updateLibrary { client in
                        if verified {
                            try client.deleteFromDevice(sessionId: item.sessionId)
                        } else {
                            try client.deleteWithoutCopy(sessionId: item.sessionId, expectedSize: item.size)
                        }
                    }
                }
            }
        }
    }

    private func run(_ operation: @escaping () async throws -> Void) {
        Task {
            do { try await operation() }
            catch { notice = Notice(error: error) }
        }
    }
}

enum RenameTarget: Identifiable {
    case device(name: String)
    case recording(id: UInt32, title: String)

    var id: String {
        switch self {
        case .device: return "device"
        case let .recording(id, _): return String(id)
        }
    }

    var initial: String {
        switch self {
        case let .device(value), let .recording(_, value): return value
        }
    }

    var label: String {
        switch self {
        case .device: return "newDeviceName"
        case .recording: return "newTitle"
        }
    }
}

struct RenameView: View {
    let model: AppModel
    let target: RenameTarget
    @Environment(\.dismiss) private var dismiss
    @FocusState private var focused: Bool
    @State private var name: String
    @State private var problem: String?
    @State private var saving = false

    init(model: AppModel, target: RenameTarget) {
        self.model = model
        self.target = target
        _name = State(initialValue: target.initial)
    }

    var body: some View {
        NavigationStack {
            Form {
                Section(t(target.label)) {
                    TextField(t(target.label), text: $name)
                        .focused($focused)
                        .submitLabel(.done)
                        .onSubmit(save)
                    if let problem {
                        Label(t(problem), systemImage: "exclamationmark.circle")
                            .foregroundStyle(.red)
                    }
                }
            }
            .navigationTitle(t("rename"))
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #else
            .frame(minWidth: 340, minHeight: 180)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(t("cancel")) { dismiss() }.disabled(saving)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(t("save"), action: save).disabled(saving)
                }
            }
            .interactiveDismissDisabled(saving)
            .onAppear { focused = true }
        }
    }

    private func save() {
        guard !saving else { return }
        let draft = name.trimmingCharacters(in: .whitespacesAndNewlines)
        if case .device = target {
            guard !draft.isEmpty else { problem = "enterName"; return }
            guard draft.utf8.count <= 31 else { problem = "nameTooLong"; return }
        }
        saving = true
        problem = nil
        Task {
            defer { saving = false }
            do {
                switch target {
                case .device:
                    try await model.changeStatus { try $0.setDeviceName(name: draft) }
                case let .recording(id, _):
                    try await model.updateLibrary { try $0.rename(sessionId: id, title: draft) }
                }
                dismiss()
            } catch {
                problem = AppProblem.key(for: error)
                AccessibilityNotification.Announcement(t(problem ?? "unexpected")).post()
            }
        }
    }
}
