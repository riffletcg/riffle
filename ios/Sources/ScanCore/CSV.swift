import Foundation

/// Comma-separated text as RFC 4180 describes it, with each record ended by a line feed.
public enum CSV {
    /// Write records as UTF-8 text with no byte-order mark.
    public static func write(_ records: [[String]]) -> Data {
        Data(records.map { $0.map(quoted).joined(separator: ",") + "\n" }.joined().utf8)
    }

    /// Read records back. A quoted field may hold commas, doubled quotes, and line breaks.
    public static func read(_ data: Data) -> [[String]] {
        var records: [[String]] = []
        var record: [String] = []
        var field = ""
        var inQuotes = false
        var characters = Array(String(decoding: data, as: UTF8.self).unicodeScalars)[...]
        if characters.first == "\u{FEFF}" {
            characters = characters.dropFirst()
        }
        func endRecord() {
            record.append(field)
            records.append(record)
            record = []
            field = ""
        }
        while let character = characters.popFirst() {
            switch (character, inQuotes) {
            case ("\"", true) where characters.first == "\"":
                field.unicodeScalars.append(characters.removeFirst())
            case ("\"", _):
                inQuotes.toggle()
            case (",", false):
                record.append(field)
                field = ""
            case ("\r", false) where characters.first == "\n":
                break
            case ("\n", false), ("\r", false):
                endRecord()
            default:
                field.unicodeScalars.append(character)
            }
        }
        if !field.isEmpty || !record.isEmpty {
            endRecord()
        }
        return records
    }

    private static func quoted(_ field: String) -> String {
        // Scalars, not characters: Swift reads a carriage return and line feed together as one character.
        guard field.unicodeScalars.contains(where: { [",", "\"", "\r", "\n"].contains($0) }) else { return field }
        return "\"" + field.replacingOccurrences(of: "\"", with: "\"\"") + "\""
    }
}

/// The two files a tester can export.
public enum Export {
    /// `collection.csv`: one row per lot.
    public static func collection(_ lots: [Lot]) -> Data {
        let header = [
            "lot_id", "game", "card_id", "name", "set_code", "edition", "collector_number",
            "art_variation", "pitch", "finish", "language", "condition", "quantity",
            "first_saved", "last_changed",
        ]
        return CSV.write(
            [header]
                + lots.map { lot in
                    let printing = lot.holding.printing
                    return [
                        lot.id.text, printing.game, printing.cardID ?? "", printing.name, printing.setCode,
                        printing.edition ?? "", printing.collectorNumber ?? "",
                        printing.artVariation ?? "", printing.pitch.map(String.init) ?? "",
                        lot.holding.finish.rawValue, printing.language,
                        lot.holding.condition?.rawValue ?? "", String(lot.quantity),
                        lot.firstSaved.rfc3339, lot.lastChanged.rfc3339,
                    ]
                })
    }

    /// `scan-trace.csv`: one row per scan, with what the scanner decided before any correction.
    public static func scanTrace(_ scans: [Scan]) -> Data {
        let header = [
            "scan_id", "scanned_at", "decision", "offered", "score", "method", "final",
            "corrected", "lot_id",
        ]
        return CSV.write(
            [header]
                + scans.map { scan in
                    [
                        scan.id.text, scan.scannedAt.rfc3339, scan.decision.rawValue,
                        scan.offered?.traceForm ?? "",
                        scan.score.map { String(format: "%.2f", $0) } ?? "", scan.method,
                        scan.saved?.traceForm ?? "", scan.corrected ? "yes" : "no",
                        scan.lotID?.text ?? "",
                    ]
                })
    }
}
