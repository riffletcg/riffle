import Foundation
import RiffleCore
import ScanCore
import ScanVision

let usage = """
    Usage:
      riffle-index build <photo-folder> <index-folder>
          Fingerprint the labelled photos in a folder by \(VisionMethod.fingerprint) and write the recognition index into
          another: \(RecognitionIndex.indexFile), the core's index, and \(RecognitionIndex.printingsFile), what each
          printing is.
      riffle-index evaluate <index-folder> <photo-folder>
          Decide labelled photos that are not in the index, and count what the scanner would do.

    A photo folder holds the pictures and a \(LabelledPhoto.manifestName) with one row per picture:
      \(LabelledPhoto.columns.joined(separator: ","))
    """

func say(_ line: String) {
    print(line)
}

func describe(_ numbers: Numbers) -> String {
    String(
        format: "accept at %.3f, lead by %.3f (%@)", numbers.threshold, numbers.margin,
        numbers.measured ? "measured on these photos" : "unmeasured starting values")
}

func build(photos folder: String, index path: String) throws {
    let photos = try LabelledPhoto.all(in: URL(fileURLWithPath: folder))
    say("Reading \(photos.count) photos from \(folder), fingerprinted by \(VisionMethod.fingerprint).")
    let built = try IndexBuilder.build(from: photos, log: say)
    try built.write(to: URL(fileURLWithPath: path))
    let printings = Set(photos.map(\.printing)).count
    say("Wrote \(printings) printings from \(built.photos) photos to \(path).")
    say("Numbers: \(describe(built.numbers)).")
}

func evaluate(index path: String, photos folder: String) throws {
    let method = try VisionMethod(index: RecognitionIndex(folder: URL(fileURLWithPath: path)))
    let photos = try LabelledPhoto.all(in: URL(fileURLWithPath: folder))
    say("Deciding \(photos.count) photos against \(method.printings.count) printings.")
    let started = Date()
    let verdicts = try IndexBuilder.verdicts(photos, with: method)
    let seconds = Date().timeIntervalSince(started)
    var (right, wrong, asked, refused) = (0, 0, 0, 0)
    for (photo, verdict) in zip(photos, verdicts) {
        switch verdict {
        case .accepted(let candidate) where isSamePrinting(a: candidate.printing, b: photo.printing): right += 1
        case .accepted(let candidate):
            wrong += 1
            say(
                "Wrong: \(photo.url.lastPathComponent) was accepted as \(candidate.printing.productID), \(photo.finish)."
            )
        case .asked: asked += 1
        case .refused, nil: refused += 1
        }
    }
    say("Accepted and right: \(right).")
    say("Accepted and wrong: \(wrong).")
    say("Asked about: \(asked).")
    say("Refused: \(refused).")
    let held = photos.filter { method.printings.contains($0.printing) }.count
    say("Photos of printings the index holds: \(held) of \(photos.count).")
    say(String(format: "Seconds per photo on this machine: %.2f.", seconds / Double(max(photos.count, 1))))
}

do {
    let arguments = Array(CommandLine.arguments.dropFirst())
    switch (arguments.first, arguments.count) {
    case ("build", 3): try build(photos: arguments[1], index: arguments[2])
    case ("evaluate", 3): try evaluate(index: arguments[1], photos: arguments[2])
    default:
        say(usage)
        exit(64)
    }
} catch {
    FileHandle.standardError.write(Data("riffle-index: \(error)\n".utf8))
    exit(1)
}
