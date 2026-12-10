import RiffleCore
import SwiftUI

/// The core's own words for its problems, which every binding and app shows through the core's
/// `message`, so the words are written once.
enum CoreWords {
    /// What the core says of a problem, in the language the app is shown in, or in English
    /// where the core has no words in it.
    static func text(_ problem: Problem) -> String {
        message(problem: problem, language: Bundle.main.preferredLocalizations.first ?? "en")
    }
}

/// What the core said of a file, an import, or a ledger, one sentence each, in its own words.
struct CoreProblems: View {
    let problems: [Problem]

    var body: some View {
        ForEach(Array(problems.enumerated()), id: \.offset) { _, problem in
            Label {
                Text(verbatim: CoreWords.text(problem)).font(.footnote)
            } icon: {
                Image(systemName: problem.severity == .error ? "exclamationmark.triangle" : "info.circle")
                    .accessibilityHidden(true)
            }
        }
    }
}
