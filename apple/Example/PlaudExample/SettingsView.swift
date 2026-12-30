import Plaud
import SwiftUI

struct SettingsView: View {
    let model: AppModel
    @State private var notice: Notice?

    var body: some View {
        Form {
            Section {
                Toggle(t("autoDownload"), isOn: Binding(get: { model.automatic }, set: { model.setAutomatic($0) }))
                    .accessibilityIdentifier("automatic-downloads")
            } footer: {
                Text(t("autoDownloadNote"))
            }

            Section {
                NavigationLink {
                    TrashView(model: model)
                } label: {
                    LabeledContent(t("trash"), value: model.recordings.filter(\.trashed).count.formatted())
                }
                Button(t("freeUp"), action: prepareCleanup)
                    .disabled(model.connection != .connected || !model.isIdle || model.busy || model.transferRunning)
                    .accessibilityIdentifier("free-up-device")
            } header: {
                Text(t("storage"))
            } footer: {
                VStack(alignment: .leading, spacing: 6) {
                    Text(t("freeUpNote"))
                    if model.connection != .connected { Text(t("disconnected")) }
                    else if !model.isIdle { Text(t("recordingActive")) }
                }
            }

            Section {
                Button(t("checkFirmware"), action: checkFirmware)
                    .disabled(model.connection != .connected || model.busy || model.transferRunning)
            } header: {
                Text(t("firmware"))
            } footer: {
                Text(t(model.session.simulated ? "noFirmwareInSimulation" : "firmwareNote"))
            }

            if model.session.simulated {
                Section {
                    Button(t("leaveSimulator")) { Task { await model.leaveSimulation() } }
                } header: {
                    Text(t(model.isLocal ? "simulated" : "bridgeDevice"))
                } footer: {
                    Text(t("simulatedNote"))
                }
            } else {
                Section(t("account")) {
                    Button(t("forgetDevice")) {
                        notice = Notice(t("forgetDeviceTitle"), message: t("forgetDeviceText"), accept: t("forgetDevice")) {
                            run { try await model.forgetDevice() }
                        }
                    }
                    Button(t("signOut"), role: .destructive) {
                        notice = Notice(t("signOutTitle"), message: t("signOutText"), accept: t("signOut"), destructive: true) {
                            run { try await model.signOut() }
                        }
                    }
                }
            }
        }
        .navigationTitle(t("settings"))
        .alert(item: $notice) { $0.alert }
    }

    private func prepareCleanup() {
        run {
            let verified = try await model.verifiedCopies()
            guard !verified.isEmpty else {
                notice = Notice(t("freeUpNothing"))
                return
            }
            let selected = model.recordings.filter { verified.contains($0.sessionId) }
            let bytes = selected.reduce(UInt64(0)) { $0 + UInt64($1.size) }
            let title = selected.count == 1 ? t("freeUpTitleOne") : t("freeUpTitle", selected.count)
            notice = Notice(title, message: t("freeUpText", fileSize(bytes)), accept: t("delete"), destructive: true) {
                run {
                    try await model.updateLibrary { client in
                        _ = try client.deleteVerifiedRecordings(sessionIds: selected.map(\.sessionId))
                    }
                }
            }
        }
    }

    private func checkFirmware() {
        run {
            if let version = try await model.firmwareUpdate() {
                notice = Notice(t("firmwareAvailable", version), message: t("firmwareNote"))
            } else {
                notice = Notice(t("firmwareCurrent"))
            }
        }
    }

    private func run(_ operation: @escaping () async throws -> Void) {
        Task {
            do { try await operation() }
            catch PlaudError.PartialDeletion { notice = Notice(t("partialDeletion")) }
            catch { notice = Notice(error: error) }
        }
    }
}

struct TrashView: View {
    let model: AppModel
    @State private var notice: Notice?

    private var trashed: [Recording] { model.recordings.filter(\.trashed) }

    var body: some View {
        List {
            if trashed.isEmpty {
                ContentUnavailableView(t("trashEmpty"), systemImage: "trash")
            } else {
                Section {
                    ForEach(trashed, id: \.sessionId) { item in
                        VStack(alignment: .leading, spacing: 5) {
                            RecordingRow(recording: item)
                            Button(t("restore")) {
                                run { try $0.restore(sessionId: item.sessionId) }
                            }
                            .buttonStyle(.borderless)
                            .disabled(model.busy || model.transferRunning)
                            .accessibilityHint(recordingTitle(item))
                        }
                    }
                } footer: {
                    Text(t("trashNote"))
                }
            }
        }
        .navigationTitle(t("trash"))
        .toolbar {
            if !trashed.isEmpty {
                ToolbarItem(placement: trailingToolbarPlacement) {
                    Button(t("emptyTrash"), role: .destructive, action: confirmEmpty)
                        .disabled(model.busy || model.transferRunning)
                }
            }
        }
        .alert(item: $notice) { $0.alert }
    }

    private func confirmEmpty() {
        let title = trashed.count == 1 ? t("emptyTrashTitleOne") : t("emptyTrashTitle", trashed.count)
        notice = Notice(title, message: t("emptyTrashText"), accept: t("delete"), destructive: true) {
            run { try $0.emptyTrash() }
        }
    }

    private func run(_ operation: @escaping (PlaudClient) throws -> Void) {
        Task {
            do { try await model.updateLibrary(operation) }
            catch { notice = Notice(error: error) }
        }
    }
}
