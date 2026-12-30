import Foundation
import Plaud

let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
defer { try? FileManager.default.removeItem(at: directory) }

let client = PlaudClient(directory: directory.path)
precondition(client.savedSerial() == nil)
do {
    _ = try client.recordings()
    fatalError("A recording library opened without an identity.")
} catch {
    precondition(error is PlaudError)
}
precondition(notePro(manufacturerData: Data()) == nil)
print("Plaud Swift SDK loaded and rejected an unsigned recording library.")
