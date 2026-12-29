import AudioToolbox
import Foundation

/// Repackages the SDK's checked Ogg Opus stream for Core Audio on systems
/// where the Ogg container cannot be opened. Opus decoding stays in the OS.
enum OggPlayback {
    enum Failure: Error {
        case invalidStream
        case coreAudio(OSStatus)
    }

    static func makeCAF(from ogg: Data) throws -> URL {
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent(UUID().uuidString, isDirectory: false)
            .appendingPathExtension("caf")
        do {
            try writeCAF(ogg, to: url)
            return url
        } catch {
            try? FileManager.default.removeItem(at: url)
            throw error
        }
    }

    private static func writeCAF(_ ogg: Data, to url: URL) throws {
        var file: AudioFileID?
        var packet = Data()
        var packetNumber: Int64 = 0
        var stream: UInt32?
        var offset = ogg.startIndex
        var skip: Int32 = 0
        var channels: Int64 = 0
        var lastGranule: Int64 = 0
        var writtenFrames: Int64 = 0
        defer {
            if let file { AudioFileClose(file) }
        }

        while offset < ogg.endIndex {
            try Task.checkCancellation()
            guard ogg.endIndex - offset >= 27, ogg[offset..<(offset + 5)].elementsEqual([79, 103, 103, 83, 0]) else {
                throw Failure.invalidStream
            }
            let flags = ogg[offset + 5]
            let granule = readLE(ogg, offset + 6, count: 8)
            let serial = UInt32(readLE(ogg, offset + 14, count: 4))
            let lacingStart = offset + 27
            let payloadStart = lacingStart + Int(ogg[offset + 26])
            guard payloadStart <= ogg.endIndex else { throw Failure.invalidStream }
            let laces = ogg[lacingStart..<payloadStart]
            let payloadEnd = payloadStart + laces.reduce(0) { $0 + Int($1) }
            guard payloadEnd <= ogg.endIndex else { throw Failure.invalidStream }
            offset = payloadEnd

            if stream == nil, flags & 2 != 0,
               payloadEnd - payloadStart >= 8,
               ogg[payloadStart..<(payloadStart + 8)].elementsEqual("OpusHead".utf8) {
                stream = serial
            }
            guard stream == serial else { continue }
            guard (flags & 1 != 0) == !packet.isEmpty else { throw Failure.invalidStream }
            if granule != UInt64.max, let value = Int64(exactly: granule) { lastGranule = value }

            var cursor = payloadStart
            for lace in laces {
                let end = cursor + Int(lace)
                packet.append(contentsOf: ogg[cursor..<end])
                cursor = end
                guard packet.count <= 65_536 else { throw Failure.invalidStream }
                if lace == 255 { continue }

                switch packetNumber {
                case 0:
                    guard packet.count >= 19, packet[18] == 0, packet[9] == 1 || packet[9] == 2 else {
                        throw Failure.invalidStream
                    }
                    skip = Int32(readLE(packet, 10, count: 2))
                    channels = Int64(packet[9])
                case 1:
                    guard packet.starts(with: "OpusTags".utf8) else { throw Failure.invalidStream }
                default:
                    let frames = try opusFrames(packet)
                    if file == nil {
                        var format = AudioStreamBasicDescription(
                            mSampleRate: 48_000, mFormatID: kAudioFormatOpus, mFormatFlags: 0,
                            mBytesPerPacket: 0, mFramesPerPacket: 0, mBytesPerFrame: 0,
                            mChannelsPerFrame: UInt32(channels), mBitsPerChannel: 0, mReserved: 0
                        )
                        try check(AudioFileCreateWithURL(url as CFURL, kAudioFileCAFType, &format, .eraseFile, &file))
                    }
                    guard let file else { throw Failure.invalidStream }
                    let byteCount = UInt32(packet.count)
                    var description = AudioStreamPacketDescription(
                        mStartOffset: 0, mVariableFramesInPacket: frames, mDataByteSize: byteCount
                    )
                    var count: UInt32 = 1
                    try packet.withUnsafeBytes { bytes in
                        guard let base = bytes.baseAddress else { throw Failure.invalidStream }
                        try check(AudioFileWritePackets(file, false, byteCount, &description, packetNumber - 2, &count, base))
                    }
                    guard count == 1 else { throw Failure.invalidStream }
                    writtenFrames += Int64(frames)
                }
                packetNumber += 1
                packet.removeAll(keepingCapacity: true)
            }
        }

        guard let file, packet.isEmpty, writtenFrames > Int64(skip) else { throw Failure.invalidStream }
        let end = lastGranule > Int64(skip) ? min(lastGranule, writtenFrames) : writtenFrames
        guard let remainder = Int32(exactly: writtenFrames - end) else { throw Failure.invalidStream }
        var table = AudioFilePacketTableInfo(
            mNumberValidFrames: end - Int64(skip),
            mPrimingFrames: skip,
            mRemainderFrames: remainder
        )
        try check(AudioFileSetProperty(file, kAudioFilePropertyPacketTableInfo, UInt32(MemoryLayout<AudioFilePacketTableInfo>.size), &table))
    }

    private static func readLE(_ data: Data, _ offset: Int, count: Int) -> UInt64 {
        (0..<count).reduce(0) { $0 | (UInt64(data[offset + $1]) << (8 * $1)) }
    }

    private static func opusFrames(_ packet: Data) throws -> UInt32 {
        guard let toc = packet.first else { throw Failure.invalidStream }
        let configuration = Int(toc >> 3)
        let duration: UInt32
        switch configuration {
        case 0..<12: duration = [480, 960, 1_920, 2_880][configuration % 4]
        case 12..<16: duration = [480, 960][configuration % 2]
        default: duration = [120, 240, 480, 960][configuration % 4]
        }
        let count: UInt32
        switch toc & 3 {
        case 0: count = 1
        case 1, 2: count = 2
        default:
            guard packet.count >= 2 else { throw Failure.invalidStream }
            count = UInt32(packet[1] & 63)
        }
        guard count > 0, count * duration <= 5_760 else { throw Failure.invalidStream }
        return count * duration
    }

    private static func check(_ status: OSStatus) throws {
        guard status == noErr else { throw Failure.coreAudio(status) }
    }
}
