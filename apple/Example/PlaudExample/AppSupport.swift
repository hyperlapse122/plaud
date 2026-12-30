import Foundation
import Plaud
import PlaudTesting
import SwiftUI

func t(_ key: String, _ arguments: CVarArg...) -> String {
    let text = NSLocalizedString(key, comment: "")
    return arguments.isEmpty ? text : String(format: text, locale: .current, arguments: arguments)
}

struct AppProblem: LocalizedError {
    let key: String

    init(_ key: String) { self.key = key }

    var errorDescription: String? { t(key) }

    static func key(for error: Error) -> String {
        if let problem = error as? AppProblem { return problem.key }
        if error is TestingError { return "bridgeFailed" }
        if let problem = error as? BluetoothProblem {
            switch problem {
            case .poweredOff: return "bluetoothOff"
            case .authorizationDenied: return "bluetoothDenied"
            case .unsupported: return "bluetoothMissing"
            case .insufficientMTU: return "insufficientMTU"
            case .connectionFailed, .subscriptionFailed: return "connectionTrouble"
            }
        }
        let message: String
        switch error as? PlaudError {
        case .SignedOut: return "signInExpired"
        case .Disconnected: return "disconnected"
        case .RegistrationRequired: return "registerText"
        case .AccountRejected: return "accountRejected"
        case .Cancelled: return "transferStopped"
        case let .Account(reason):
            let account = reason.lowercased()
            if account.contains("-16010") { return "boundElsewhere" }
            if account.contains("http status 401") { return "signInExpired" }
            if account.contains("response key must") { return "responseKeyInvalid" }
            if account.contains("could not send the request") { return "offline" }
            return "server"
        case let .InvalidInput(reason), let .Device(reason), let .Library(reason):
            message = reason.lowercased()
        default:
            message = String(describing: error).lowercased()
        }
        let codes: [(String, [String])] = [
            ("boundElsewhere", ["-16010", "another plaud account", "registered to another", "boundelsewhere"]),
            ("accountRejected", ["accountrejected", "account rejected", "signature was rejected", "belongs to another account"]),
            ("signInExpired", ["401", "expired", "signinexpired"]),
            ("wrongPassword", ["wrongpassword", "invalid credentials", "wrong password", "refused password"]),
            ("transferStopped", ["cancelled", "canceled", "transferstopped"]),
            ("disconnected", ["disconnected", "connection closed", "link lost", "not connected"]),
            ("recordingActive", ["recordingactive", "recording is active", "recording is already active", "while recording", "device is recording"]),
            ("transferInterrupted", ["device stopped the recording transfer"]),
            ("listUnavailable", ["device sent no recording list"]),
            ("usbDisk", ["usbdisk", "usb disk", "usb storage", "usb drive"]),
            ("storageFull", ["storagefull", "not enough space", "storage is full", "recorder is full"]),
            ("microphoneFailed", ["microphonefailed", "microphone"]),
            ("batteryEmpty", ["batteryempty", "battery is empty", "battery is low", "charge the recorder"]),
            ("updating", ["updating", "installing an update", "firmware update to finish"]),
            ("settingNotApplied", ["settingnotapplied", "setting was not applied", "did not apply this setting"]),
            ("nameTooLong", ["nametoolong", "31 bytes", "31 utf-8 bytes"]),
            ("noCopy", ["noverifiedcopy", "verified copy", "checked copy"]),
            ("offline", ["offline", "network", "connection refused", "dns"]),
            ("recordingChanged", ["recording changed", "review the new size"]),
            ("previewUnavailable", ["no complete audio page"]),
            ("notPlayable", ["notplayable", "corrupt", "unsupported audio", "audio is damaged"]),
            ("fileFailed", ["filefailed", "file system", "permission denied"]),
            ("server", ["server", "http"]),
        ]
        return codes.first { _, markers in markers.contains { message.contains($0) } }?.0 ?? "unexpected"
    }
}

struct BridgeConfiguration: Equatable {
    let url: String
    let token: String

    static var launch: BridgeConfiguration? {
        let process = ProcessInfo.processInfo
        func value(_ flag: String, _ variable: String) -> String? {
            if let index = process.arguments.firstIndex(of: flag),
               process.arguments.indices.contains(index + 1) {
                return process.arguments[index + 1]
            }
            return process.environment[variable]
        }
        guard let url = value("--gatt-url", "PLAUD_TEST_GATT_URL"), !url.isEmpty,
              let token = value("--gatt-token", "PLAUD_TEST_TOKEN"), !token.isEmpty,
              !url.hasPrefix("$("), !token.hasPrefix("$(") else { return nil }
        return .init(url: url, token: token)
    }
}

func recordingTitle(_ recording: Recording) -> String {
    recording.title.isEmpty ? recordingDate(recording.sessionId) : recording.title
}

func recordingDate(_ id: UInt32, locale: Locale = .current, calendar: Calendar = .current,
                   now: Date = .now) -> String {
    let date = Date(timeIntervalSince1970: Double(id))
    let style = Date.FormatStyle(locale: locale, calendar: calendar, timeZone: calendar.timeZone)
        .month(.wide).day()
    let sameYear = calendar.isDate(date, equalTo: now, toGranularity: .year)
    return date.formatted(sameYear ? style.weekday(.abbreviated) : style.year())
}

func recordingTime(_ id: UInt32, locale: Locale = .current, calendar: Calendar = .current) -> String {
    Date(timeIntervalSince1970: Double(id)).formatted(
        Date.FormatStyle(time: .shortened, locale: locale, calendar: calendar, timeZone: calendar.timeZone)
    )
}

func clockTime(_ seconds: Double) -> String {
    let value = Int(max(0, seconds))
    if value >= 3_600 {
        return String(format: "%d:%02d:%02d", value / 3_600, (value / 60) % 60, value % 60)
    }
    return String(format: "%d:%02d", value / 60, value % 60)
}

func fileSize(_ bytes: UInt64) -> String {
    ByteCountFormatter.string(fromByteCount: Int64(clamping: bytes), countStyle: .file)
}

var trailingToolbarPlacement: ToolbarItemPlacement {
    #if os(iOS)
    .topBarTrailing
    #else
    .primaryAction
    #endif
}
