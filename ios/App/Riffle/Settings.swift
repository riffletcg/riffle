import RiffleCore
import ScanCore
import SwiftUI

/// The scan settings, and the way to the About screen.
struct SettingsView: View {
    @Environment(ScanSession.self) private var session
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        @Bindable var session = session
        NavigationStack {
            Form {
                Section {
                    Picker("When two printings are close", selection: $session.settings.mode) {
                        Text("Ask which printing it is").tag(ScanMode.ask)
                        Text("Save the best match").tag(ScanMode.firstMatch)
                    }
                    .pickerStyle(.inline)
                    .labelsHidden()
                    .accessibilityIdentifier("mode")
                } header: {
                    Text("When two printings are close")
                } footer: {
                    switch session.settings.mode {
                    case .ask:
                        Text(
                            "A card is saved at once only when one printing clearly leads. When two are close, the scanner asks which it is."
                        )
                    case .firstMatch:
                        Text(
                            "A card is saved as its best match even when another printing is close, so more cards are saved wrongly. Any saved card can be corrected on the Saved tab."
                        )
                    }
                }
                Section {
                    Picker("Set", selection: $session.settings.setLock) {
                        Text("Any set").tag(String?.none)
                        ForEach(session.lockableSets, id: \.self) { Text($0).tag(String?.some($0)) }
                    }
                    .pickerStyle(.navigationLink)
                    .accessibilityIdentifier("set-lock")
                    Picker("Language", selection: $session.settings.languageLock) {
                        Text("Any language").tag(String?.none)
                        ForEach(session.lockableLanguages, id: \.self) { Text(languageName($0)).tag(String?.some($0)) }
                    }
                    .pickerStyle(.navigationLink)
                    .accessibilityIdentifier("language-lock")
                } header: {
                    Text("Scan only")
                } footer: {
                    Text(
                        "A card from another set or in another language is asked about, never saved without a question. The choices are the sets and languages of the loaded index."
                    )
                }
                Section {
                    NavigationLink("About Riffle") { AboutView() }
                        .accessibilityIdentifier("about")
                }
            }
            .screenStyle()
            .navigationTitle("Settings")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                        .accessibilityIdentifier("done")
                }
            }
        }
    }
}
