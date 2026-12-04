import ScanCore
import SwiftUI

extension Color {
    /// The one colour of the app. It fills and outlines; words stay black on it or beside it,
    /// since purple words on white would be too faint to read.
    static let riffle = Color(red: 168 / 255, green: 85 / 255, blue: 247 / 255)
}

/// The look of everything that can be pressed: black words on purple, or on white inside a
/// purple outline.
struct Pressable: ViewModifier {
    var filled = true

    func body(content: Content) -> some View {
        content
            .font(.headline)
            .foregroundStyle(.black)
            .multilineTextAlignment(.center)
            .padding(.vertical, 12)
            .padding(.horizontal, 16)
            .frame(maxWidth: .infinity, minHeight: 44)
            .background(filled ? Color.riffle : Color.white, in: .rect(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).stroke(Color.riffle, lineWidth: 2))
    }
}

extension View {
    /// Keep content to a width that reads comfortably, centred on a wide screen such as an
    /// iPad's. A phone is narrower than this, so nothing changes there.
    func readableWidth(_ width: CGFloat = 640) -> some View {
        frame(maxWidth: width).frame(maxWidth: .infinity)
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

extension Printing {
    /// The identifiers printed on the card, in one line a person can check against it.
    var identifiers: String {
        var parts = [cardID, "set \(setCode)"].compactMap { $0 }
        if let edition, edition != "none" {
            parts.append("\(edition) edition")
        }
        if let collectorNumber {
            parts.append("number \(collectorNumber)")
        }
        if let artVariation {
            parts.append(artVariation)
        }
        if let pitch {
            parts.append("pitch \(pitch)")
        }
        if language != "en" {
            parts.append(language)
        }
        return parts.joined(separator: ", ")
    }
}

extension Finish {
    var label: String {
        switch self {
        case .normal: "Normal"
        case .rainbowFoil: "Rainbow foil"
        case .coldFoil: "Cold foil"
        default: rawValue
        }
    }
}

extension Condition {
    var label: String {
        switch self {
        case .nearMint: "Near mint"
        case .lightlyPlayed: "Lightly played"
        case .moderatelyPlayed: "Moderately played"
        case .heavilyPlayed: "Heavily played"
        case .damaged: "Damaged"
        }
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

/// The menus that choose a finish and a condition, wherever one is chosen.
struct FinishMenu: View {
    @Binding var finish: Finish

    var body: some View {
        Menu {
            Picker("Finish", selection: $finish) {
                ForEach(Finish.known + (Finish.known.contains(finish) ? [] : [finish]), id: \.self) {
                    Text($0.label).tag($0)
                }
            }
        } label: {
            Label(finish.label, systemImage: "sparkles").modifier(Pressable(filled: false))
        }
        .accessibilityLabel("Finish: \(finish.label)")
        .accessibilityHint("Changes the finish.")
        .accessibilityIdentifier("finish-menu")
    }
}

struct ConditionMenu: View {
    @Binding var condition: Condition?

    var body: some View {
        Menu {
            Picker("Condition", selection: $condition) {
                Text("Not set").tag(Condition?.none)
                ForEach(Condition.allCases, id: \.self) {
                    Text($0.label).tag(Condition?.some($0))
                }
            }
        } label: {
            Label(condition?.label ?? "Condition not set", systemImage: "square.stack").modifier(
                Pressable(filled: false))
        }
        .accessibilityLabel("Condition: \(condition?.label ?? "not set")")
        .accessibilityHint("Changes the condition.")
        .accessibilityIdentifier("condition-menu")
    }
}
