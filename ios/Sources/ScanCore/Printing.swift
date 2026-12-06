import Foundation

/// One printing of a card, by what is printed on it.
///
/// Every game prints a name, a set, and a language. Flesh and Blood also prints a card id,
/// and prints one id in several editions and art variations, so every field here takes part
/// in equality. Magic prints neither a card id nor an edition.
public struct Printing: Hashable, Codable, Sendable {
    /// The game the printing belongs to, such as `fab` or `mtg`.
    public var game: String
    public var cardID: String?
    public var name: String
    public var setCode: String
    /// `alpha`, `unlimited`, `first`, or `none` for a set printed in one edition.
    public var edition: String?
    public var collectorNumber: String?
    /// The art or frame variant, or nil for the normal art.
    public var artVariation: String?
    /// 1, 2, or 3 for a card printed in a pitch triplet.
    public var pitch: Int?
    /// An IETF language tag, such as `en`.
    public var language: String

    public init(
        game: String = ScanCore.game, cardID: String? = nil, name: String, setCode: String, edition: String? = nil,
        collectorNumber: String? = nil, artVariation: String? = nil, pitch: Int? = nil, language: String = "en"
    ) {
        self.game = game
        self.cardID = cardID
        self.name = name
        self.setCode = setCode
        self.edition = edition
        self.collectorNumber = collectorNumber
        self.artVariation = artVariation
        self.pitch = pitch
        self.language = language
    }

    /// Read a printing as the app writes it, or as the platform writes a printings file: with
    /// no game, which the index then gives, and `none` for the normal art.
    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        let art = try fields.decodeIfPresent(String.self, forKey: .artVariation)
        self.init(
            game: try fields.decodeIfPresent(String.self, forKey: .game) ?? ScanCore.game,
            cardID: try fields.decodeIfPresent(String.self, forKey: .cardID),
            name: try fields.decode(String.self, forKey: .name),
            setCode: try fields.decode(String.self, forKey: .setCode),
            edition: try fields.decodeIfPresent(String.self, forKey: .edition),
            collectorNumber: try fields.decodeIfPresent(String.self, forKey: .collectorNumber),
            artVariation: art == "none" || art == "" ? nil : art,
            pitch: try fields.decodeIfPresent(Int.self, forKey: .pitch),
            language: try fields.decodeIfPresent(String.self, forKey: .language) ?? "en")
    }

    enum CodingKeys: String, CodingKey {
        case game
        case cardID = "card_id"
        case name
        case setCode = "set_code"
        case edition
        case collectorNumber = "collector_number"
        case artVariation = "art_variation"
        case pitch
        case language
    }
}

/// How a copy is made. A finish this build has not heard of keeps its own value.
public struct Finish: RawRepresentable, Hashable, Codable, Sendable {
    public var rawValue: String

    public init(rawValue: String) {
        self.rawValue = rawValue
    }

    public static let normal = Finish(rawValue: "normal")
    public static let rainbowFoil = Finish(rawValue: "rainbow-foil")
    public static let coldFoil = Finish(rawValue: "cold-foil")
    public static let known = [normal, rainbowFoil, coldFoil]
}

public enum Condition: String, CaseIterable, Codable, Sendable {
    case nearMint = "NM"
    case lightlyPlayed = "LP"
    case moderatelyPlayed = "MP"
    case heavilyPlayed = "HP"
    case damaged = "DMG"
}

/// What the copies in one lot share: a printing in one finish and condition.
public struct Holding: Hashable, Codable, Sendable {
    public var printing: Printing
    public var finish: Finish
    public var condition: Condition?

    public init(_ printing: Printing, finish: Finish = .normal, condition: Condition? = nil) {
        self.printing = printing
        self.finish = finish
        self.condition = condition
    }

    /// The form the scan trace uses: `card_id/set_code/edition/collector_number/art_variation/finish`.
    public var traceForm: String {
        [
            printing.cardID ?? "", printing.setCode, printing.edition ?? "",
            printing.collectorNumber ?? "", printing.artVariation ?? "", finish.rawValue,
        ].joined(separator: "/")
    }

    /// Whether another holding is the same printing in the same finish, whatever its condition.
    public func isSameCopy(as other: Holding) -> Bool {
        printing == other.printing && finish == other.finish
    }
}

/// The game a printing belongs to when nothing names another: the game this build scans.
public let game = "fab"
