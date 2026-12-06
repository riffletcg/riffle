import Foundation

/// An instant, kept in UTC, with the offset of the place it was recorded.
///
/// The offset is stored beside the instant so an export reads the same wherever and whenever
/// it is written.
public struct Timestamp: Hashable, Sendable {
    /// Milliseconds since 1970-01-01T00:00:00Z.
    public var milliseconds: Int64
    /// Seconds east of UTC.
    public var utcOffset: Int

    public init(milliseconds: Int64, utcOffset: Int) {
        self.milliseconds = milliseconds
        self.utcOffset = utcOffset
    }

    public init(_ date: Date = Date(), in zone: TimeZone = .current) {
        self.init(
            milliseconds: Int64((date.timeIntervalSince1970 * 1000).rounded(.down)),
            utcOffset: zone.secondsFromGMT(for: date))
    }

    public var date: Date {
        Date(timeIntervalSince1970: Double(milliseconds) / 1000)
    }

    /// The RFC 3339 form with the recorded offset, to the second: `2026-12-01T19:02:11-05:00`.
    public var rfc3339: String {
        Self.formatter(offset: utcOffset).string(from: date)
    }

    /// The same form to the millisecond, as the store keeps a time: `2026-12-01T19:02:11.250-05:00`.
    public var exact: String {
        let seconds = rfc3339
        let fraction = String(format: ".%03lld", (milliseconds % 1000 + 1000) % 1000)
        // The fraction goes after the seconds, which end 19 characters in, before the offset.
        return String(seconds.prefix(19)) + fraction + String(seconds.dropFirst(19))
    }

    /// Read either form back; nil if the text is neither.
    public init?(rfc3339 text: String) {
        guard
            let date = Self.formatter(offset: 0, fractional: true).date(from: text)
                ?? Self.formatter(offset: 0).date(from: text)
        else { return nil }
        var offset = 0
        let zone = text.suffix(6)
        if let sign = zone.first, sign == "+" || sign == "-" {
            let parts = zone.dropFirst().split(separator: ":").compactMap { Int($0) }
            guard parts.count == 2 else { return nil }
            offset = (parts[0] * 3600 + parts[1] * 60) * (sign == "-" ? -1 : 1)
        }
        self.init(milliseconds: Int64((date.timeIntervalSince1970 * 1000).rounded()), utcOffset: offset)
    }

    private static func formatter(offset: Int, fractional: Bool = false) -> ISO8601DateFormatter {
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions =
            fractional ? [.withInternetDateTime, .withFractionalSeconds] : [.withInternetDateTime]
        formatter.timeZone = TimeZone(secondsFromGMT: offset)
        return formatter
    }
}
