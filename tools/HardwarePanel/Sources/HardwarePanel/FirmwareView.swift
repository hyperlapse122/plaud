import SwiftUI
import UniformTypeIdentifiers

struct FirmwareView: View {
    @Bindable var firmware: FirmwareRun
    @State private var showingPicker = false
    @State private var showingOutput = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Firmware startup")
                        .font(.title2.weight(.semibold))
                        .accessibilityAddTraits(.isHeader)
                    Text("Run the local Plaud CLI against a firmware file to inspect startup in Renode.")
                        .foregroundStyle(.secondary)
                }

                GroupBox {
                    VStack(alignment: .leading, spacing: 12) {
                        HStack {
                            Button("Choose firmware file…") { showingPicker = true }
                            if let image = firmware.selectedFile {
                                Text(image.lastPathComponent)
                                    .lineLimit(2)
                                    .textSelection(.enabled)
                            } else {
                                Text("No file selected").foregroundStyle(.secondary)
                            }
                            Spacer()
                        }
                        Button {
                            Task { await firmware.start() }
                        } label: {
                            Label("Run local firmware", systemImage: "play.fill")
                        }
                        .buttonStyle(.borderedProminent)
                        .disabled(firmware.selectedFile == nil)
                    }
                    .padding(6)
                    .disabled(firmware.isRunning)
                }

                switch firmware.state {
                case .ready:
                    EmptyView()
                case .running:
                    HStack {
                        ProgressView().controlSize(.small)
                        Text("Running firmware startup…")
                    }
                case .failed(let message):
                    Label(message, systemImage: "exclamationmark.circle")
                case .finished(let result):
                    results(result)
                }

                Divider()

                VStack(alignment: .leading, spacing: 10) {
                    Label("Firmware hardware controls unavailable", systemImage: "lock")
                        .font(.headline)
                    Text("The firmware must reach the device drivers before it can receive button input or update the display. See docs/renode.md for the current stop address.")
                        .foregroundStyle(.secondary)
                }
            }
            .padding(18)
            .frame(maxWidth: 950, alignment: .leading)
            .frame(maxWidth: .infinity)
        }
        .fileImporter(isPresented: $showingPicker, allowedContentTypes: [.data]) { selection in
            switch selection {
            case .success(let url): firmware.selectedFile = url
            case .failure: firmware.selectionFailed()
            }
        }
    }

    private func results(_ result: FirmwareResult) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(result.termination)
                .font(.headline)
                .accessibilityAddTraits(.isHeader)
            if result.output.contains("The on-chip ROM and board peripherals are unavailable.") {
                Text("Startup stopped before reaching the display, indicator, controls or USB.")
                    .foregroundStyle(.secondary)
            } else {
                Text("The CLI did not report reaching the display, indicator, controls or USB.")
                    .foregroundStyle(.secondary)
            }

            ForEach(result.banks) { bank in
                GroupBox("Bank \(bank.number)") {
                    VStack(alignment: .leading, spacing: 4) {
                        if bank.lines.isEmpty {
                            Text("No checkpoint reported.").foregroundStyle(.secondary)
                        } else {
                            Text(bank.lines.joined(separator: "\n"))
                                .font(.callout.monospaced())
                                .textSelection(.enabled)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(4)
                }
            }

            DisclosureGroup("CLI output", isExpanded: $showingOutput) {
                if result.output.isEmpty {
                    Text("The CLI produced no output.").foregroundStyle(.secondary)
                } else {
                    Text(result.output)
                        .font(.caption.monospaced())
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                if result.truncated {
                    Text("Output display limited to the first 256 KiB.")
                        .foregroundStyle(.secondary)
                }
            }
        }
    }
}
