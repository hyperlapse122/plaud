import AppKit
import SwiftUI

@main
struct HardwarePanelApp: App {
    @NSApplicationDelegateAdaptor(PanelAppDelegate.self) private var delegate
    @State private var model = PanelModel()
    @State private var firmware = FirmwareRun()

    var body: some Scene {
        Window("Note Pro Hardware Panel", id: "hardware-panel") {
            TabView {
                ModelView(model: model)
                    .tabItem { Label("Model", systemImage: "rectangle.on.rectangle") }

                FirmwareView(firmware: firmware)
                    .tabItem { Label("Firmware", systemImage: "cpu") }
            }
            .padding(18)
            .frame(minWidth: 690, minHeight: 540)
            .task(id: model.generation) { await model.poll() }
        }
        .defaultSize(width: 820, height: 740)
    }
}

@MainActor
final class PanelAppDelegate: NSObject, NSApplicationDelegate {
    func applicationWillFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.regular)
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.activate()
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }
}
