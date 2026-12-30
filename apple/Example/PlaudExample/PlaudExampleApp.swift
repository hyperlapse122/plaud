import SwiftUI
#if os(iOS)
import UIKit
#elseif os(macOS)
import AppKit
#endif

@main
struct PlaudExampleApp: App {
    @State private var model = AppModel()
    @Environment(\.scenePhase) private var scenePhase

    var body: some Scene {
        #if os(macOS)
        Window("Plaud Example", id: "main") {
            content
                .frame(minWidth: 440, minHeight: 360)
        }
        .defaultSize(width: 860, height: 640)
        #else
        WindowGroup { content }
        #endif
    }

    private var content: some View {
        Group {
            if let problem = model.startupProblem {
                ContentUnavailableView {
                    Label(t(problem), systemImage: "exclamationmark.circle")
                } actions: {
                    Button(t("tryAgain")) { Task { await model.start() } }
                }
            } else if !model.ready {
                ProgressView(t("preparing"))
            } else if model.session == .signedOut {
                NavigationStack { WelcomeView(model: model) }
            } else if model.needsDevice {
                NavigationStack { ChooseDeviceView(model: model) }
            } else {
                LibraryNavigation(model: model)
            }
        }
        .task {
            if ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] == nil {
                await model.start()
            }
        }
        .onChange(of: scenePhase) { _, phase in
            #if os(iOS)
            if phase != .inactive { model.setBackground(phase == .background) }
            #elseif os(macOS)
            if phase == .active { model.setBackground(false) }
            #endif
        }
        #if os(macOS)
        .onReceive(NSWorkspace.shared.notificationCenter.publisher(for: NSWorkspace.didWakeNotification)) { _ in
            model.setBackground(false)
        }
        #endif
    }
}

private struct LibraryNavigation: View {
    private enum Section: String, CaseIterable {
        case recordings, device, settings

        var icon: String {
            switch self {
            case .recordings: "waveform"
            case .device: "recordingtape"
            case .settings: "gearshape"
            }
        }
    }

    let model: AppModel
    @State private var selection: Section? = .recordings
    @State private var compactColumn: NavigationSplitViewColumn = .detail

    var body: some View {
        #if os(iOS)
        if UIDevice.current.userInterfaceIdiom == .pad {
            sidebarNavigation
        } else {
            TabView {
                ForEach(Section.allCases, id: \.self) { section in
                    NavigationStack { screen(section) }
                        .tabItem { Label(t(section.rawValue), systemImage: section.icon) }
                }
            }
        }
        #else
        sidebarNavigation
        #endif
    }

    private var sidebarNavigation: some View {
        NavigationSplitView(preferredCompactColumn: $compactColumn) {
            List(Section.allCases, id: \.self, selection: $selection) { section in
                NavigationLink(value: section) {
                    Label(t(section.rawValue), systemImage: section.icon)
                }
                .accessibilityIdentifier("section-\(section.rawValue)")
            }
            .listStyle(.sidebar)
            .navigationSplitViewColumnWidth(min: 150, ideal: 185)
        } detail: {
            let section = selection ?? .recordings
            NavigationStack { screen(section) }
                .id(section)
        }
    }

    @ViewBuilder
    private func screen(_ section: Section) -> some View {
        switch section {
        case .recordings: RecordingsView(model: model)
        case .device: DeviceView(model: model)
        case .settings: SettingsView(model: model)
        }
    }
}

struct Notice: Identifiable {
    let id = UUID()
    let title: String
    let message: String?
    let accept: String
    let destructive: Bool
    let action: (() -> Void)?

    init(_ title: String, message: String? = nil, accept: String = t("ok"),
         destructive: Bool = false, action: (() -> Void)? = nil) {
        self.title = title
        self.message = message
        self.accept = accept
        self.destructive = destructive
        self.action = action
    }

    init(error: Error) { self.init(t(AppProblem.key(for: error))) }

    var alert: Alert {
        let message = message.map { Text($0) }
        guard let action else { return Alert(title: Text(title), message: message, dismissButton: .default(Text(accept))) }
        let confirm: Alert.Button = destructive ? .destructive(Text(accept), action: action) : .default(Text(accept), action: action)
        return Alert(title: Text(title), message: message, primaryButton: confirm, secondaryButton: .cancel(Text(t("cancel"))))
    }
}

struct ConnectionRecovery: View {
    let model: AppModel
    @Environment(\.openURL) private var openURL

    var body: some View {
        if let problem = model.problem {
            Text(t(problem))
                .foregroundStyle(.secondary)
                .accessibilityIdentifier("connection-problem")
            if problem == "bluetoothDenied", let url = bluetoothSettingsURL {
                Button(t("openSettings")) { openURL(url) }
            }
        }
    }

    private var bluetoothSettingsURL: URL? {
        #if os(iOS)
        URL(string: UIApplication.openSettingsURLString)
        #elseif os(macOS)
        URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Bluetooth")
        #endif
    }
}
