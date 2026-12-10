// The Swift binding gives the answers the native and WebAssembly builds give. The cases and
// the golden calls are the ones `engine/bindings/tests/bindings.rs` reads, so every build is
// held to the same codes and the same bytes.
import CryptoKit
import Foundation
import RiffleEngine
import Testing

/// The engine's folder, found from this file's place in the repository.
private let engine = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent().deletingLastPathComponent()

private typealias Object = [String: Any]

/// A file's text, by its path from `engine/`, with its line endings as they are.
private func text(_ path: String) throws -> String {
    String(decoding: try Data(contentsOf: engine.appendingPathComponent(path)), as: UTF8.self)
}

private func parsed(_ text: String) throws -> Any {
    try JSONSerialization.jsonObject(with: Data(text.utf8), options: [.fragmentsAllowed])
}

/// A value written as compact JSON text.
private func written(_ value: Any) throws -> String {
    let options: JSONSerialization.WritingOptions = [.fragmentsAllowed, .withoutEscapingSlashes]
    return String(decoding: try JSONSerialization.data(withJSONObject: value, options: options), as: UTF8.self)
}

private func sha256(_ text: String) -> String {
    SHA256.hash(data: Data(text.utf8)).map { String(format: "%02x", $0) }.joined()
}

/// A game's behaviours as the repository keeps them, as `run` takes them.
private func behaviours(_ game: String) throws -> Object {
    let folder = "behaviours/\(game)/"
    let names = try FileManager.default.contentsOfDirectory(atPath: engine.appendingPathComponent(folder).path)
    var documents = Object()
    for name in names where name.hasSuffix(".json") && name != "manifest.json" {
        documents[name] = try text(folder + name)
    }
    return ["manifest": try text(folder + "manifest.json"), "documents": documents]
}

/// A game's stand-in catalog, named as a catalog release names itself.
private func catalog(_ game: String) throws -> Object {
    let file = try text("contracts/fixtures/\(game).json")
    let read = try parsed(file) as! Object
    var named: Object = [
        "dataset": "catalog", "version": "fixture.2", "manifest_sha256": sha256(file), "names": read["names"]!,
    ]
    named["products"] = read["products"]
    return named
}

/// Magic's behaviours as the platform publishes them, built from the catalog release of a digest.
private func published(_ digest: String) throws -> Object {
    let release: Object = [
        "manifest_version": "2.0.0",
        "dataset": "behaviours",
        "version": "0.20261202.0",
        "build_id": "20261202T130000Z-c0ffeec",
        "created": "2026-12-02T13:00:00Z",
        "built_from": [["dataset": "catalog", "version": "fixture.2", "manifest_sha256": digest]],
        "coverage": ["feeds": [], "excluded": [], "behaviours": ["mtg": ["items_tested": 1.0]]],
    ]
    let documents = try behaviours("mtg")["documents"] as! [String: String]
    let released = Dictionary(uniqueKeysWithValues: documents.map { ("behaviours/\($0.key)", $0.value) })
    return ["release": try written(release), "documents": released]
}

private func example(_ name: String) throws -> Object {
    try parsed(text("contracts/examples/\(name)")) as! Object
}

/// What an example experiment reads, as `run` takes it.
private func inputs(_ name: String) throws -> Object {
    let definition = try example(name)
    let releases = definition["releases"] as! Object
    let run = definition["run"] as! Object
    let file = { (path: Any?) throws -> String in try text("contracts/examples/\(path as! String)") }
    var given: Object = [
        "list": try file(definition["list"]), "catalog": try file((releases["catalog"] as! Object)["path"]),
    ]
    if releases["behaviours"] != nil {
        given["behaviours"] = try behaviours(definition["game"] as! String)
    }
    if let opponent = run["opponent"] {
        given["opponent"] = try file(opponent)
    }
    if let recipe = run["recipe"] {
        given["format"] = try file(recipe)
    }
    return given
}

/// The state `reset` deals from a seed and a table.
private func dealt(_ given: Any) throws -> Any {
    let pair = given as! [Any]
    let setup = try written(resolve(pair[1]))
    let read = try parsed(reset(seed: (pair[0] as! NSNumber).doubleValue, setup: setup)) as! Object
    #expect((read["problems"] as! [Any]).isEmpty)
    return read["state"]!
}

/// What a source object of cases.json gives, or nil when no source has the name.
private func source(_ name: String, _ given: Any) throws -> Any? {
    switch name {
    case "file": try text(given as! String)
    case "document": try parsed(text(given as! String))
    case "json": try written(resolve(given))
    case "behaviours": try behaviours(given as! String)
    case "catalog": try catalog(given as! String)
    case "example": try example(given as! String)
    case "inputs": try inputs(given as! String)
    case "published": try published(given as! String)
    case "reset": try dealt(given)
    default: nil
    }
}

/// A value with another put at a JSON pointer's parts, or with what is there taken out when
/// the other is null. The place just past an array's end adds the value to it.
private func putting(_ given: Any, at parts: ArraySlice<String>, in value: Any) -> Any {
    let part = parts.first!
    let rest = parts.dropFirst()
    if var array = value as? [Any] {
        let index = Int(part)!
        if !rest.isEmpty {
            array[index] = putting(given, at: rest, in: array[index])
        } else if given is NSNull {
            array.remove(at: index)
        } else if index == array.count {
            array.append(given)
        } else {
            array[index] = given
        }
        return array
    }
    var object = value as! Object
    if !rest.isEmpty {
        object[part] = putting(given, at: rest, in: object[part]!)
    } else {
        object[part] = given is NSNull ? nil : given
    }
    return object
}

private func parts(_ pointer: String) -> ArraySlice<String> {
    pointer.split(separator: "/", omittingEmptySubsequences: false).dropFirst().map(String.init)[...]
}

/// An argument of a case, made from what cases.json writes.
private func resolve(_ given: Any) throws -> Any {
    if let array = given as? [Any] {
        return try array.map(resolve)
    }
    guard let object = given as? Object else {
        return given
    }
    let names = object.keys.filter { $0 != "set" }
    if names.count == 1, var made = try source(names[0], object[names[0]]!) {
        for (pointer, value) in object["set"] as? Object ?? [:] {
            made = putting(try resolve(value), at: parts(pointer), in: made)
        }
        return made
    }
    return try object.mapValues(resolve)
}

/// The value at a JSON pointer, or nil when there is none.
private func at(_ value: Any, _ pointer: String) -> Any? {
    parts(pointer).reduce(Optional(value)) { inner, part in
        if let array = inner as? [Any], let index = Int(part), array.indices.contains(index) {
            return array[index]
        }
        return (inner as? Object)?[part]
    }
}

/// Call a function of the binding with the arguments of a case.
private func call(_ name: String, _ args: [Any]) -> String {
    let string = { (at: Int) in args[at] as! String }
    let number = { (at: Int) in (args[at] as! NSNumber).doubleValue }
    switch name {
    case "coverage": return coverage(list: string(0), catalog: string(1), behaviours: string(2))
    case "run": return run(definition: string(0), inputs: string(1))
    case "reset": return reset(seed: number(0), setup: string(1))
    case "step": return step(state: string(0), action: UInt32(number(1)))
    case "record": return record(state: string(0), context: string(1))
    default: fatalError("there is no function \(name)")
    }
}

/// Run each case of a file, check its answer, and give each answer's SHA-256.
private func checked(_ file: String, _ key: String) throws -> [String] {
    let cases = (try parsed(text(file)) as! Object)[key] as! [Object]
    return try cases.map { entry in
        let name = entry["name"] as! String
        let answer = call(entry["call"] as! String, try resolve(entry["args"]!) as! [Any])
        let read = try parsed(answer)
        for (pointer, expected) in entry["expect"] as! Object {
            let got = at(read, pointer) as? NSObject
            #expect(got == (expected as? NSObject), "\(name) \(pointer): \(answer.prefix(400))")
        }
        // A record names the platform it was made on, so only the part a call names is held
        // to its digest.
        let part = (entry["sha256_of"] as? String).map { at(read, $0) as! String }
        return sha256(part ?? answer)
    }
}

@Test func everyRefusalGivesTheCodeTheNativeBuildGives() throws {
    _ = try checked("bindings/tests/cases.json", "cases")
}

@Test func theGoldenCallsGiveTheNativeBuildsAnswersByteForByte() throws {
    let golden = (try parsed(text("bindings/tests/golden.json")) as! Object)["calls"] as! [Object]
    let digests = try checked("bindings/tests/golden.json", "calls")
    for (call, digest) in zip(golden, digests) {
        let (name, kept) = (call["name"] as! String, call["sha256"] as! String)
        #expect(digest == kept, "\(name) differs")
    }
}

@Test func versionAnswersInTheEnvelopeWithEachGamesPolicies() throws {
    let read = try parsed(version()) as! Object
    let names = { (policies: Any?) in Set((policies as! [Object]).map { $0["name"] as! String }) }
    let seats = read["seats"] as! Object
    #expect((read["problems"] as! [Any]).isEmpty)
    #expect(read["games"] as! [String] == ["mtg", "fab"])
    for game in ["mtg", "fab"] {
        #expect(names(seats[game]).isSubset(of: names(read["policies"])), "\(game)")
    }
}
