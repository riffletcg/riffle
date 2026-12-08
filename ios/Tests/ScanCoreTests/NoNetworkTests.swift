import Foundation
import Testing

/// Names that code needs before it can open a connection. None may appear in what ships.
private let networkNames = [
    "URLSession", "URLRequest", "NSURLConnection", "NWConnection", "NWListener", "import Network",
    "CFNetwork", "CFSocket", "CFStream", "WebKit", "WKWebView", "SFSafari", "MultipeerConnectivity",
    "CloudKit", "socket(", "getaddrinfo", "http://", "https://",
]

private func swiftFiles(under folder: String) throws -> [URL] {
    let root = iosFolder.appendingPathComponent(folder)
    let files =
        FileManager.default.enumerator(at: root, includingPropertiesForKeys: nil)?.compactMap { $0 as? URL } ?? []
    return files.filter { $0.pathExtension == "swift" }
}

/// The one address the app may name: its source, which a link opens in the browser, outside
/// the app. The app itself opens no connection to it.
private let sourceLink = #"Link("Source", destination: URL(string: "https://github.com/riffletcg/riffle")!)"#

@Suite("Nothing leaves the phone")
struct NoNetworkTests {
    @Test("No source file of the package or the app names anything that can open a connection")
    func noNetworkCode() throws {
        let files = try swiftFiles(under: "Sources") + swiftFiles(under: "App/Riffle")
        #expect(files.count > 10, "The check found too few files to mean anything.")
        var links = 0
        for file in files {
            var text = try String(contentsOf: file, encoding: .utf8)
            links += text.components(separatedBy: sourceLink).count - 1
            text = text.replacingOccurrences(of: sourceLink, with: "")
            for name in networkNames {
                #expect(!text.contains(name), "\(file.lastPathComponent) names \(name)")
            }
        }
        #expect(links <= 1, "The source is linked \(links) times; once is enough.")
    }

    @Test("The package depends on no other package than the core's binding, which opens no connection")
    func noDependencies() throws {
        let manifest = try String(contentsOf: iosFolder.appendingPathComponent("Package.swift"), encoding: .utf8)
        let packages = manifest.components(separatedBy: ".package(").dropFirst()
        #expect(packages.map { $0.prefix { $0 != ")" } } == [#"path: "../core/bindings/swift""#])
        let binding = iosFolder.appendingPathComponent("../core/bindings/swift/Sources")
        let files =
            FileManager.default.enumerator(at: binding, includingPropertiesForKeys: nil)?.compactMap { $0 as? URL }
            ?? []
        #expect(!files.isEmpty, "The core's binding has not been generated.")
        for file in files where file.pathExtension == "swift" {
            let text = try String(contentsOf: file, encoding: .utf8)
            for name in networkNames {
                #expect(!text.contains(name), "\(file.lastPathComponent) names \(name)")
            }
        }
    }
}
