import SwiftUI

@main
struct PlaudExampleApp: App {
    @State private var model = AppModel()
    @Environment(\.scenePhase) private var scenePhase

    var body: some Scene {
        WindowGroup {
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
                    TabView {
                        NavigationStack { RecordingsView(model: model) }
                            .tabItem { Label(t("recordings"), systemImage: "waveform") }
                        NavigationStack { DeviceView(model: model) }
                            .tabItem { Label(t("device"), systemImage: "recordingtape") }
                        NavigationStack { SettingsView(model: model) }
                            .tabItem { Label(t("settings"), systemImage: "gearshape") }
                    }
                }
            }
            .task {
                if ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] == nil {
                    await model.start()
                }
            }
            .onChange(of: scenePhase) { _, phase in
                if phase != .inactive { model.setBackground(phase == .background) }
            }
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
            if problem == "bluetoothDenied", let url = URL(string: UIApplication.openSettingsURLString) {
                Button(t("openSettings")) { openURL(url) }
            }
        }
    }
}
