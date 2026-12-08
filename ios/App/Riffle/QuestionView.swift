import ScanCore
import SwiftUI

/// The question the scanner asks when it cannot tell which printing a card is.
struct QuestionView: View {
    let question: ScanSession.Question
    @Environment(ScanSession.self) private var session

    var body: some View {
        NavigationStack {
            List {
                Section {
                    ForEach(question.alternatives, id: \.printing) { candidate in
                        Button {
                            session.answer(candidate.printing)
                        } label: {
                            PrintingText(printing: candidate.printing)
                        }
                        .accessibilityHint("Saves the card as this printing.")
                    }
                } header: {
                    Text(reason).font(.body).foregroundStyle(Color.primary).textCase(nil)
                } footer: {
                    Text(
                        "It will be saved with the finish \(Finish.label(session.finish)). Nothing is saved until you choose."
                    )
                }
                Section {
                    NavigationLink("None of these") {
                        PrintingForm(title: "Enter the card", finish: session.finish, condition: session.condition) {
                            session.save($0)
                        }
                    }
                    Button("Leave it out") { session.skip() }
                        .accessibilityIdentifier("leave-out")
                }
            }
            .screenStyle()
            .navigationTitle("Which printing is this?")
            .navigationBarTitleDisplayMode(.inline)
        }
        .accessibilityIdentifier("question")
    }

    private var reason: LocalizedStringResource {
        switch question.doubt {
        case .lookAlike: "These printings look alike, and the scanner cannot tell them apart."
        case .codeVeto: "The code printed on the card names another printing than the picture matches."
        case .lock:
            "The picture matches a printing outside the set or language scans are limited to. The limits are in Settings."
        }
    }
}
