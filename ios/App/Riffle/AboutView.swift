import SwiftUI

/// The version, the licence, where the source is, what happens to a person's data, and the
/// accessibility statement.
struct AboutView: View {
    /// Where the source is. The app opens no connection, so it is shown to copy, not to follow.
    private let source = "github.com/riffletcg/riffle"

    var body: some View {
        Form {
            Section {
                LabeledContent("Version", value: version)
            }
            Section("Licence") {
                Text(
                    "Riffle is free software under the GNU Affero General Public License, version 3 or later. You may share it and change it under that licence, and its source is open to everyone."
                )
                LabeledContent("Source") {
                    Text(verbatim: source).textSelection(.enabled)
                }
            }
            Section("Privacy") {
                Text(
                    "Everything you save stays on this device. There is no account, and the app has no code that can open a network connection. No photo is kept: a frame from the camera or a photo you choose is read and let go. Your list leaves the device only when you export it."
                )
            }
            Section("Accessibility") {
                Text(
                    "Riffle aims to meet the Web Content Accessibility Guidelines (WCAG) 2.2 at level AA on every screen. It works with VoiceOver and with every text size, and it tells you each scan's result by speech, sound, and touch, never by colour alone."
                )
                Text(
                    "An automated audit checks the screens in Riffle's tests. An automated check finds only some barriers, so a person also goes through the app by hand before each release."
                )
                Text(
                    "If something is hard or impossible for you to use, open an issue at \(source)/issues and say which screen it was and what happened."
                )
                .textSelection(.enabled)
            }
        }
        .screenStyle()
        .navigationTitle("About Riffle")
        .navigationBarTitleDisplayMode(.inline)
    }

    private var version: String {
        let info = Bundle.main.infoDictionary
        let number = info?["CFBundleShortVersionString"] as? String ?? "?"
        let build = info?["CFBundleVersion"] as? String ?? "?"
        return String(localized: "\(number) (build \(build))")
    }
}
