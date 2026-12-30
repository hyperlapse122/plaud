import AppKit
import SwiftUI

@main
struct HardwarePanelApp: App {
    @NSApplicationDelegateAdaptor(PanelAppDelegate.self) private var delegate
    @State private var model = PanelModel()

    var body: some Scene {
        Window("Note Pro Hardware Panel", id: "hardware-panel") {
            TabView {
                ModelView(model: model)
                    .tabItem { Label("Model", systemImage: "rectangle.on.rectangle") }

                FirmwareView(board: delegate.board)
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
    let board = FirmwareBoard()
    private var signals: [any DispatchSourceSignal] = []

    func applicationWillFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.regular)
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.activate()
        // Control-C in the terminal that opened the panel must stop the board too.
        signals = [SIGINT, SIGTERM, SIGHUP].map { number in
            signal(number, SIG_IGN)
            let source = DispatchSource.makeSignalSource(signal: number, queue: .main)
            source.setEventHandler {
                // The wait for the board blocks the main queue if it starts from there.
                RunLoop.main.perform { MainActor.assumeIsolated { NSApp.terminate(nil) } }
            }
            source.resume()
            return source
        }
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard board.isActive else { return .terminateNow }
        Task {
            await board.stop()
            sender.reply(toApplicationShouldTerminate: true)
        }
        return .terminateLater
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }
}
