import Foundation

/// Comma-separated text as RFC 4180 describes it. The core writes the exported files; this
/// reads a file a person made, such as the manifest of a folder of photos, and an export back.
public enum CSV {
    /// Read records. A quoted field may hold commas, doubled quotes, and line breaks.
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
}
