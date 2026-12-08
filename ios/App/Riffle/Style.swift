import RiffleCore
import ScanCore
import SwiftUI

extension Color {
    /// The brand's purple, #A855F7: the asset catalog's Brand colour, written by
    /// scripts/brand/icons.py. It fills and outlines in light and dark alike; words on it stay
    /// black, which reads at 5.3 to 1, where white would not.
    static let riffle = Color("Brand")

    /// The brand's colour for words and controls, the asset catalog's AccentColor: deep purple,
    /// #3B0764, on light backgrounds, and the brand purple lightened to #C084FC on dark ones.
    /// Each reads at more than 4.5 to 1 on every background the system draws in its scheme.
    static let riffleText = Color("AccentColor")
}

/// The look of everything that can be pressed: black words on purple, or words in the
/// scheme's own colour inside a purple outline.
struct Pressable: ViewModifier {
    var filled = true

    func body(content: Content) -> some View {
        content
            .font(.headline)
            .foregroundStyle(filled ? Color.black : Color.primary)
            .multilineTextAlignment(.center)
            .padding(.vertical, 12)
            .padding(.horizontal, 16)
            .frame(maxWidth: .infinity, minHeight: 44)
            .background(filled ? AnyShapeStyle(Color.riffle) : AnyShapeStyle(.background), in: .rect(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).stroke(Color.riffle, lineWidth: 2))
    }
}

extension View {
    /// Keep content to a width that reads comfortably, centred on a wide screen such as an
    /// iPad's. A phone is narrower than this, so nothing changes there.
    func readableWidth(_ width: CGFloat = 640) -> some View {
        frame(maxWidth: width).frame(maxWidth: .infinity)
    }

    /// The look of a screen's content: the brand's colour on controls, and every word in the
    /// primary colour. The system's secondary grey, which it gives a section's header and
    /// footer and a picker's value, reads at less than 4.5 to 1, below WCAG 2.2 AA. The bars
    /// keep the system's own colours, as the guidelines ask.
    func screenStyle() -> some View {
        tint(Color.riffleText).foregroundStyle(Color.primary, Color.primary)
    }

    /// A box with the brand's outline, on the scheme's background.
    func outlined() -> some View {
        padding(16)
            .background(.background, in: .rect(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).stroke(Color.riffle, lineWidth: 2))
    }
}

struct RiffleButtonStyle: ButtonStyle {
    var filled = true

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .modifier(Pressable(filled: filled))
            .opacity(configuration.isPressed ? 0.6 : 1)
    }
}

/// The words for an edition as the collection file writes it: `none`, `alpha`, `first`, or
/// `unlimited`, or another the index names.
enum Edition {
    static func label(_ edition: String) -> String {
        switch edition {
        case "none", "": String(localized: "No edition")
        case "alpha": String(localized: "Alpha")
        case "first": String(localized: "1st edition")
        case "unlimited": String(localized: "Unlimited")
        default: edition
        }
    }
}

/// The words for a finish as the collection file writes it, such as `rainbow-foil`, or
/// another the index names.
enum Finish {
    static func label(_ finish: String) -> String {
        switch finish {
        case "normal": String(localized: "Normal")
        case "rainbow-foil": String(localized: "Rainbow foil")
        case "cold-foil": String(localized: "Cold foil")
        case "foil": String(localized: "Foil")
        case "etched": String(localized: "Etched")
        default: finish
        }
    }
}

extension [String] {
    /// The parts in one line, separated as the person's language separates a list of labels:
    /// with commas in English, and no "and".
    var listed: String { formatted(.list(type: .and, width: .narrow)) }

    /// The values to choose from: every one the core lists for the game, and the current one
    /// if it is another.
    func keeping(_ current: String) -> [String] {
        contains(current) ? self : self + [current]
    }
}

/// The name of a language in the person's own language, from its tag.
func languageName(_ tag: String) -> String {
    Locale.current.localizedString(forIdentifier: tag) ?? tag
}

extension Printing {
    /// The identifiers printed on the card, in one line a person can check against it.
    var identifiers: String {
        var parts = [cardId, String(localized: "set \(setCode)")].compactMap { $0 }
        if let edition, edition != "none" {
            parts.append(Edition.label(edition))
        }
        if let collectorNumber {
            parts.append(String(localized: "number \(collectorNumber)"))
        }
        if let artVariation {
            parts.append(artVariation)
        }
        if let pitch {
            parts.append(String(localized: "pitch \(Int(pitch))"))
        }
        // A Magic frame or border is named only where it is not the common one.
        if let frame, frame != "2015" {
            parts.append(String(localized: "frame \(frame)"))
        }
        if let border, border != "black" {
            parts.append(String(localized: "border \(border)"))
        }
        if promo == true {
            parts.append(String(localized: "promo"))
        }
        if language != "en" {
            parts.append(languageName(language))
        }
        return parts.listed
    }
}

extension Condition {
    var label: String {
        switch self {
        case .nearMint: String(localized: "Near mint")
        case .lightlyPlayed: String(localized: "Lightly played")
        case .moderatelyPlayed: String(localized: "Moderately played")
        case .heavilyPlayed: String(localized: "Heavily played")
        case .damaged: String(localized: "Damaged")
        }
    }
}

/// A message in place of a screen's content, such as an empty list. It scrolls, so it is
/// never cut off at the largest text sizes.
struct Message: View {
    let title: LocalizedStringKey
    let symbol: String
    let detail: LocalizedStringKey

    var body: some View {
        ScrollView {
            VStack(spacing: 12) {
                Image(systemName: symbol).font(.largeTitle).foregroundStyle(Color.riffle).accessibilityHidden(true)
                Text(title).font(.title2.bold()).accessibilityAddTraits(.isHeader)
                Text(detail).font(.body)
            }
            .multilineTextAlignment(.center)
            .padding(24)
            .readableWidth()
        }
        .defaultScrollAnchor(.center)
    }
}

/// A card named in words: its name, then the identifiers printed on it. No picture is shown.
struct PrintingText: View {
    var printing: Printing

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(printing.name).font(.headline)
            Text(printing.identifiers).font(.subheadline)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }
}

/// The choice of a finish, in a menu or in a form, from the finishes the core lists for the game.
struct FinishPicker: View {
    @Binding var finish: String
    let game: String

    var body: some View {
        Picker("Finish", selection: $finish) {
            ForEach(printingChoices(game: game).finishes.keeping(finish), id: \.self) {
                Text(Finish.label($0)).tag($0)
            }
        }
    }
}

/// The choice of a condition, in a menu or in a form, from the conditions the core lists.
struct ConditionPicker: View {
    @Binding var condition: Condition?
    let game: String

    var body: some View {
        Picker("Condition", selection: $condition) {
            Text("Not set").tag(Condition?.none)
            ForEach(printingChoices(game: game).conditions, id: \.self) { Text($0.label).tag(Condition?.some($0)) }
        }
    }
}

/// The menus that choose a finish and a condition, wherever one is chosen.
struct FinishMenu: View {
    @Binding var finish: String
    let game: String

    var body: some View {
        Menu {
            FinishPicker(finish: $finish, game: game)
        } label: {
            Label(Finish.label(finish), systemImage: "sparkles").modifier(Pressable(filled: false))
        }
        .accessibilityLabel(Text("Finish: \(Finish.label(finish))"))
        .accessibilityHint(Text("Changes the finish."))
        .accessibilityIdentifier("finish-menu")
    }
}

struct ConditionMenu: View {
    @Binding var condition: Condition?
    let game: String

    var body: some View {
        Menu {
            ConditionPicker(condition: $condition, game: game)
        } label: {
            Label(condition?.label ?? String(localized: "Condition not set"), systemImage: "square.stack")
                .modifier(Pressable(filled: false))
        }
        .accessibilityLabel(Text("Condition: \(condition?.label ?? String(localized: "not set"))"))
        .accessibilityHint(Text("Changes the condition."))
        .accessibilityIdentifier("condition-menu")
    }
}

/// A currency's code, such as USD, typed into a field with its label above it.
struct CurrencyField: View {
    let label: LocalizedStringKey
    @Binding var code: String

    /// The currency of the phone's region, or US dollars where the region has none.
    static var regional: String { Locale.current.currency?.identifier ?? "USD" }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label).font(.subheadline).accessibilityHidden(true)
            // A placeholder's grey reads at less than 4.5 to 1, so the field shows none.
            TextField(label, text: $code, prompt: Text(verbatim: ""))
                .textInputAutocapitalization(.characters)
                .autocorrectionDisabled()
                .accessibilityIdentifier("currency")
        }
    }
}
