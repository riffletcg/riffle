import Foundation
import RiffleCore

// The rows of the local database the app reads itself, imports and their rows, as the sync
// contract (`core/contracts/sync/README.md`) gives their JSON. The core gives every row as JSON
// text.

/// A JSON value as a problem's parameter, read into the core's `Value`.
struct StoredValue: Decodable {
    let value: Value?

    init(from decoder: Decoder) throws {
        let single = try decoder.singleValueContainer()
        if let flag = try? single.decode(Bool.self) {
            value = .boolean(flag)
        } else if let whole = try? single.decode(Int64.self) {
            value = .integer(whole)
        } else if let number = try? single.decode(Double.self) {
            value = .number(number)
        } else if let text = try? single.decode(String.self) {
            value = .text(text)
        } else if let texts = try? single.decode([String].self) {
            value = .texts(texts)
        } else {
            value = (try? single.decode([String: String].self)).map(Value.map)
        }
    }
}

/// A problem as a row keeps it.
struct StoredProblem: Decodable {
    let code: String
    let severity: String?
    let path: String?
    let params: [String: StoredValue]?

    var problem: Problem {
        Problem(
            code: code, severity: severity == "warning" ? .warning : .error, path: path ?? "",
            params: (params ?? [:]).compactMapValues(\.value))
    }
}

/// A printing as a row keeps it, and as a printings file lists it.
struct StoredPrinting: Codable {
    var game: String
    var cardId: String?
    var name: String
    var setCode: String
    var edition: String?
    var collectorNumber: String?
    var artVariation: String?
    var pitch: UInt32?
    var language: String
    var frame: String?
    var border: String?
    var promo: Bool?

    init(_ printing: Printing) {
        game = printing.game
        cardId = printing.cardId
        name = printing.name
        setCode = printing.setCode
        edition = printing.edition
        collectorNumber = printing.collectorNumber
        artVariation = printing.artVariation
        pitch = printing.pitch
        language = printing.language
        frame = printing.frame
        border = printing.border
        promo = printing.promo
    }

    var printing: Printing {
        Printing(
            game: game, cardId: cardId, name: name, setCode: setCode, edition: edition,
            collectorNumber: collectorNumber, artVariation: artVariation, pitch: pitch, language: language,
            frame: frame, border: border, promo: promo)
    }
}

/// A holding as a row keeps it, its condition by the name the core writes, such as `near_mint`.
struct StoredHolding: Decodable {
    var printing: StoredPrinting
    var finish: String
    var condition: String?

    var holding: Holding {
        Holding(
            printing: printing.printing, finish: finish,
            condition: condition.flatMap { name in Self.conditions.first { $0.value == name }?.key })
    }

    private static let conditions: [Condition: String] = [
        .nearMint: "near_mint", .lightlyPlayed: "lightly_played", .moderatelyPlayed: "moderately_played",
        .heavilyPlayed: "heavily_played", .damaged: "damaged",
    ]
}

/// Read a row's record, whose keys are in snake case.
func decoded<Row: Decodable>(_ type: Row.Type, from record: String) -> Row? {
    let decoder = JSONDecoder()
    decoder.keyDecodingStrategy = .convertFromSnakeCase
    return try? decoder.decode(type, from: Data(record.utf8))
}

/// Write a record as JSON, with keys in snake case and nothing for a value absent.
func encoded(_ fields: some Encodable) -> String {
    let encoder = JSONEncoder()
    encoder.keyEncodingStrategy = .convertToSnakeCase
    encoder.outputFormatting = .sortedKeys
    // The records are plain text and numbers, which always encode.
    return String(decoding: try! encoder.encode(fields), as: UTF8.self)
}

extension Date {
    /// A time as the core writes one, such as `2026-12-01T19:02:11.250-05:00`.
    public init?(coreTime text: String) {
        let reader = ISO8601DateFormatter()
        reader.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        guard let date = reader.date(from: text) else { return nil }
        self = date
    }
}
