import Foundation
import RiffleCore

/// The numbers an index is built with, which the core decides every scan by: the score a
/// card must reach, the lead it must have, how much each reading counts, and whether a printed
/// code rules out other printings. They are data, measured on labelled photos where there are
/// enough of them.
public struct Numbers: Hashable, Codable, Sendable {
    public var threshold: Double
    public var margin: Double
    public var pictureWeight: Double
    public var codeWeight: Double
    public var numberWeight: Double
    public var languageWeight: Double
    public var codeVetoes: Bool
    /// Whether the threshold and margin were measured on photos, or are starting values.
    public var measured: Bool

    public init(
        threshold: Double, margin: Double, pictureWeight: Double, codeWeight: Double, numberWeight: Double,
        languageWeight: Double, codeVetoes: Bool, measured: Bool
    ) {
        self.threshold = threshold
        self.margin = margin
        self.pictureWeight = pictureWeight
        self.codeWeight = codeWeight
        self.numberWeight = numberWeight
        self.languageWeight = languageWeight
        self.codeVetoes = codeVetoes
        self.measured = measured
    }

    enum CodingKeys: String, CodingKey {
        case threshold, margin, measured
        case pictureWeight = "picture_weight"
        case codeWeight = "code_weight"
        case numberWeight = "number_weight"
        case languageWeight = "language_weight"
        case codeVetoes = "code_vetoes"
    }
}

extension Numbers {
    /// Measure the threshold and the margin on labelled cards, keeping the weights and the veto.
    ///
    /// The core measures them by the rule it decides every scan by. Returns nil when no card
    /// was ranked rightly, since nothing can be measured then.
    public func measured(on probes: [Probe]) -> Numbers? {
        let calibration = calibrate(probes: probes)
        guard let threshold = calibration.threshold, let margin = calibration.margin else { return nil }
        var numbers = self
        (numbers.threshold, numbers.margin, numbers.measured) = (threshold, margin, true)
        return numbers
    }
}
