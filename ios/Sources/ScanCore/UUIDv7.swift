import Foundation

extension UUID {
    /// Make a version 7 UUID (RFC 9562): 48 bits of Unix milliseconds, then random bits.
    ///
    /// Ids made later sort later, so lots and scans keep the order they were saved in.
    public static func v7(
        at time: Timestamp = Timestamp(),
        using generator: inout some RandomNumberGenerator
    ) -> UUID {
        var bytes = [UInt8](repeating: 0, count: 16)
        for index in 0..<6 {
            bytes[index] = UInt8(truncatingIfNeeded: time.milliseconds >> (8 * (5 - index)))
        }
        for index in 6..<16 {
            bytes[index] = generator.next()
        }
        // The version nibble, then the RFC's variant bits.
        bytes[6] = (bytes[6] & 0x0F) | 0x70
        bytes[8] = (bytes[8] & 0x3F) | 0x80
        return bytes.withUnsafeBytes { UUID(uuid: $0.loadUnaligned(as: uuid_t.self)) }
    }

    public static func v7(at time: Timestamp = Timestamp()) -> UUID {
        var generator = SystemRandomNumberGenerator()
        return v7(at: time, using: &generator)
    }

    /// The lowercase text form the exports use.
    public var text: String {
        uuidString.lowercased()
    }
}
