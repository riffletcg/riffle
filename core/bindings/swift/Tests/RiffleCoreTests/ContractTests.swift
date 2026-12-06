import Foundation
import Testing

import RiffleCore

/// The folder that holds the core, found from this file's place in the repository.
private let core = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent().deletingLastPathComponent()
private let contracts = core.appendingPathComponent("contracts")
private let sealedRows = core.deletingLastPathComponent().appendingPathComponent("target/contracts/sealed")

private typealias Object = [String: Any]

/// A value of a vector, compared as JSON whatever the order of an object's keys.
private func json(_ text: String) throws -> NSObject {
    let data = Data(text.utf8)
    return try JSONSerialization.jsonObject(with: data, options: [.fragmentsAllowed]) as! NSObject
}

/// A value as the text of its JSON, for a function that takes a row's contents.
private func written(_ value: Any) throws -> String {
    let data = try JSONSerialization.data(withJSONObject: value, options: [.sortedKeys])
    return String(decoding: data, as: UTF8.self)
}

private func read(_ path: String) throws -> String {
    try String(contentsOf: contracts.appendingPathComponent(path), encoding: .utf8)
}

private func readVectors(_ path: String) throws -> [Object] {
    let vectors = try read(path).split(separator: "\n").map { try json(String($0)) as! Object }
    #expect(!vectors.isEmpty, "no vectors were found in \(path)")
    return vectors
}

/// A result's JSON as the vectors hold it, which is without its stamp.
private func withoutStamp(_ written: String) throws -> NSObject {
    var result = try json(written) as! [String: NSObject]
    let stamp = result.removeValue(forKey: "stamp") as! Object
    #expect(stamp["core_version"] as? String == version())
    return result as NSObject
}

private func text(_ object: Object, _ key: String) -> String {
    object[key] as! String
}

private func number(_ object: Object, _ key: String) -> UInt32 {
    (object[key] as! NSNumber).uint32Value
}

private func spaceKeys(_ object: Object) -> [SpaceKey] {
    (object["keys"] as! [Object]).map { SpaceKey(keyId: text($0, "key_id"), key: text($0, "key")) }
}

/// Run the list text vectors through the Swift binding.
///
/// The results are also written as the core's own JSON, one line each, to the file named by
/// `RIFFLE_CONTRACT_OUT`, to be compared byte for byte with the Rust run's.
@Test func listTextIsReadAsTheVectorsSay() throws {
    var lines = ""
    for vector in try readVectors("list-text/vectors.jsonl") {
        let list = parseList(game: text(vector, "game"), text: text(vector, "input"))
        let line = listTextToJson(list: list)
        lines += line + "\n"
        #expect(try withoutStamp(line) == vector["expected"] as! NSObject, "\(text(vector, "name"))")
    }
    if let out = ProcessInfo.processInfo.environment["RIFFLE_CONTRACT_OUT"] {
        try lines.write(toFile: out, atomically: true, encoding: .utf8)
    }
}

@Test func dataCrossesAsPlainValues() throws {
    let read = parseList(game: "mtg", text: "4 Lightning Bolt (STA) 42 *F*\n0 Island")
    #expect(read.entries.count == 1)
    let entry = read.entries[0]
    #expect(entry.count == 4)
    #expect(entry.name == "Lightning Bolt")
    #expect(entry.setCode == "STA")
    #expect(entry.finish == "foil")
    #expect(read.problems.count == 1)
    let problem = read.problems[0]
    #expect(problem.code == "list.zero_count")
    #expect(problem.severity == .warning)
    #expect(problem.params == ["name": .text("Island")])
}

@Test func aBooleanCrossesAsOne() {
    let item = TableRow(columns: [
        "game_id": .text("mtg"), "item_id": .text("lotus"), "name": .text("Black Lotus"),
        "reserved": .boolean(true),
    ])
    let printing = TableRow(columns: [
        "game_id": .text("mtg"), "item_id": .text("lotus"), "product_id": .text("lotus-lea-232"),
        "full_art": .boolean(false),
    ])
    let dataset = searchDataset(game: "mtg", release: nil, items: [item], printings: [printing], names: [])
    #expect(dataset.rows.count == 1)
    #expect(dataset.rows[0].fields["reserved"] == .boolean(true))
    #expect(dataset.rows[0].fields["full_art"] == .boolean(false))
}

@Test func cardsAreRecognisedAsTheVectorsSay() throws {
    let index = try Data(contentsOf: contracts.appendingPathComponent("recognition/fixture.index"))
    let info = loadIndex(name: "contract", bytes: index)
    #expect(info.entries == 7 && info.problems.isEmpty)
    for vector in try readVectors("recognition/vectors.jsonl") {
        let (read, session) = (vector["signals"] as! Object, vector["settings"] as! Object)
        let signals = Signals(
            code: read["code"] as? String, number: read["number"] as? String,
            language: read["language"] as? String)
        let settings = ScanSettings(
            mode: text(session, "mode") == "ask" ? .ask : .firstMatch,
            setLock: session["set_lock"] as? String, languageLock: session["language_lock"] as? String,
            candidates: number(session, "candidates"))
        let scan = recognize(
            name: "contract", fingerprint: text(vector, "fingerprint"), signals: signals,
            settings: settings)
        let result = try withoutStamp(scanToJson(scan: scan))
        #expect(result == vector["expected"] as! NSObject, "\(text(vector, "name"))")
    }
    #expect(unloadIndex(name: "contract"))
}

@Test func printedTextIsReadAsTheVectorsSay() throws {
    for vector in try readVectors("recognition/printed-text.jsonl") {
        let signals = readPrinted(game: text(vector, "game"), lines: vector["lines"] as! [String])
        let read = ["code": signals.code, "number": signals.number, "language": signals.language]
        #expect(read.compactMapValues { $0 } as NSDictionary == vector["expected"] as! NSDictionary, "\(text(vector, "name"))")
    }
}

@Test func anIndexBuiltHereIsTheFixtureByteForByte() throws {
    let fixture = try json(read("recognition/index.json")) as! Object
    let spec = fixture["spec"] as! Object
    let weight = { (key: String) in (spec[key] as! NSNumber).doubleValue }
    let entries = (fixture["entries"] as! [Object]).map {
        IndexEntry(
            productId: text($0, "product_id"), illustrationId: $0["illustration_id"] as? String,
            finish: text($0, "finish"), printedCode: $0["printed_code"] as? String,
            printedNumber: $0["printed_number"] as? String, lang: text($0, "lang"),
            fingerprint: text($0, "fingerprint"))
    }
    let built = buildIndex(
        spec: IndexSpec(
            game: text(spec, "game"), release: spec["release"] as? String,
            modelVersion: text(spec, "model_version"), metric: text(spec, "metric"),
            fingerprintBytes: number(spec, "fingerprint_bytes"), threshold: weight("threshold"),
            margin: weight("margin"), pictureWeight: weight("picture_weight"),
            codeWeight: weight("code_weight"), numberWeight: weight("number_weight"),
            languageWeight: weight("language_weight"), codeVetoes: spec["code_vetoes"] as! Bool),
        entries: entries)
    #expect(built.problems.isEmpty)
    let file = try Data(contentsOf: contracts.appendingPathComponent("recognition/fixture.index"))
    #expect(built.bytes == file)
}

/// Open what a vector seals, through the function it names.
private func open(_ function: String, _ given: Object) -> Opened {
    let argument = { (key: String) in text(given, key) }
    switch function {
    case "unlock_by_recovery":
        return unlockByRecovery(
            userId: argument("user_id"), keyId: argument("key_id"), wrapped: argument("wrapped"),
            words: argument("words"))
    case "recovery_words":
        return recoveryWords(
            userId: argument("user_id"), keyId: argument("key_id"),
            masterKey: argument("master_key"),
            recoveryWrappedByMaster: argument("recovery_wrapped_by_master"))
    case "unlock_by_prf":
        return unlockByPrf(
            userId: argument("user_id"), keyId: argument("key_id"), wrapped: argument("wrapped"),
            prfOutput: argument("prf_output"), credentialId: argument("credential_id"))
    case "unlock_by_passphrase":
        let stretch = given["kdf_params"] as! Object
        let params = KdfParams(
            algorithm: text(stretch, "algorithm"), memoryKib: number(stretch, "memory_kib"),
            iterations: number(stretch, "iterations"), parallelism: number(stretch, "parallelism"),
            salt: text(stretch, "salt"))
        return unlockByPassphrase(
            userId: argument("user_id"), keyId: argument("key_id"), wrapped: argument("wrapped"),
            kdfParams: params, passphrase: argument("passphrase"))
    case "unlock_by_approval":
        return unlockByApproval(
            userId: argument("user_id"), requestId: argument("request_id"),
            approval: argument("approval"), deviceSecretKey: argument("device_secret_key"))
    case "unwrap_space_key":
        return unwrapSpaceKey(
            spaceId: argument("space_id"), keyId: argument("key_id"),
            masterKey: argument("master_key"), wrapped: argument("wrapped"))
    case "decrypt_row":
        return decryptRow(
            keys: spaceKeys(given), keyId: argument("key_id"), spaceId: argument("space_id"),
            rowId: argument("row_id"), version: number(given, "version"),
            ciphertext: argument("ciphertext"))
    default:
        fatalError("no function \(function)")
    }
}

@Test func whatWasSealedOpensAsTheVectorsSay() throws {
    for vector in try readVectors("crypto/vectors.jsonl") {
        let opened = open(text(vector, "function"), vector["arguments"] as! Object)
        let (expected, name) = (vector["expected"] as! Object, text(vector, "name"))
        #expect(opened.opened == expected["opened"] as? String, "\(name)")
        let wanted = (expected["problems"] as? [Object] ?? []).map { text($0, "code") }
        #expect(opened.problems.map(\.code) == wanted, "\(name)")
    }
}

/// Make an account's keys here and seal each of them, as vectors any binding can open.
private func sealedHere() -> [Object] {
    let made = { (part: String) in "\(part), made by swift" }
    let (user, space, row, request) = (made("user"), made("space"), made("row"), made("request"))
    let account = newAccount(userId: user)
    let (master, keys) = (account.masterKey!, account.keys!)
    let ofAccount: Object = ["user_id": user, "key_id": keys.keyId]
    let with = { (more: Object) in ofAccount.merging(more) { $1 } }

    let (prf, passphrase) = ("AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8", made("a passphrase"))
    let byPrf = wrapByPrf(
        userId: user, keyId: keys.keyId, masterKey: master, prfOutput: prf, credentialId: "credential")
    let byPassphrase = wrapByPassphrase(
        userId: user, keyId: keys.keyId, masterKey: master, passphrase: passphrase)
    let stretch = byPassphrase.kdfParams!
    let device = newDeviceKeys()
    let approval = approveDevice(
        userId: user, requestId: request, masterKey: master, devicePublicKey: device.publicKey!)
    let newKey = newSpaceKey(spaceId: space, masterKey: master)
    let (spaceKey, contents) = (newKey.key!, #"{"sealed_by":"swift"}"#)
    let sealedRow = encryptRow(key: spaceKey, spaceId: space, rowId: row, version: 3, plaintext: contents)

    let sealed: [(String, Object, String)] = [
        (
            "unlock_by_recovery",
            with(["wrapped": keys.wrappedByRecovery, "words": account.recoveryWords!]), master
        ),
        (
            "unlock_by_prf",
            with(["wrapped": byPrf.sealed!, "prf_output": prf, "credential_id": "credential"]), master
        ),
        (
            "unlock_by_passphrase",
            with([
                "wrapped": byPassphrase.sealed!, "passphrase": passphrase,
                "kdf_params": [
                    "algorithm": stretch.algorithm, "memory_kib": stretch.memoryKib,
                    "iterations": stretch.iterations, "parallelism": stretch.parallelism,
                    "salt": stretch.salt,
                ] as Object,
            ]), master
        ),
        (
            "unlock_by_approval",
            [
                "user_id": user, "request_id": request, "approval": approval.sealed!,
                "device_secret_key": device.secretKey!,
            ], master
        ),
        (
            "unwrap_space_key",
            [
                "space_id": space, "key_id": spaceKey.keyId, "master_key": master,
                "wrapped": newKey.wrappedByMaster!,
            ], spaceKey.key
        ),
        (
            "decrypt_row",
            [
                "keys": [["key_id": spaceKey.keyId, "key": spaceKey.key]], "key_id": spaceKey.keyId,
                "space_id": space, "row_id": row, "version": 3, "ciphertext": sealedRow.sealed!,
            ], contents
        ),
    ]
    return sealed.map { ["function": $0, "arguments": $1, "expected": ["opened": $2]] }
}

/// Seal an account's keys for the other bindings, and open what every binding sealed.
@Test func whatAnyBindingSealedOpensHere() throws {
    try FileManager.default.createDirectory(at: sealedRows, withIntermediateDirectories: true)
    let lines = try sealedHere().map { try written($0) + "\n" }.joined()
    try lines.write(
        to: sealedRows.appendingPathComponent("swift.jsonl"), atomically: true, encoding: .utf8)
    for file in try FileManager.default.contentsOfDirectory(at: sealedRows, includingPropertiesForKeys: nil) {
        for line in try String(contentsOf: file, encoding: .utf8).split(separator: "\n") {
            let vector = try json(String(line)) as! Object
            let function = text(vector, "function")
            let opened = open(function, vector["arguments"] as! Object)
            let expected = vector["expected"] as! Object
            #expect(
                opened.opened == text(expected, "opened"),
                "\(function), sealed in \(file.lastPathComponent)")
        }
    }
}

@Test func theSampleArenaLogIsReadAsTheContractSays() throws {
    let log = try Data(contentsOf: contracts.appendingPathComponent("imports/arena/sample.log"))
    let result = try withoutStamp(gameLogToJson(log: parseArenaLog(log: log)))
    #expect(try result == json(read("imports/arena/sample.json")))
}

/// Make a row, send it, take the service's answer and another device's row, and sign out.
@Test func aRoundOfSyncGoesAsTheContractSays() throws {
    let plan = try json(read("sync/round.json")) as! Object
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: folder) }
    let database = folder.appendingPathComponent("round.db").path
    let (space, held) = (text(plan, "space_id"), plan["keyring"] as! Object)
    let keys = spaceKeys(held)
    let keyring = Keyring(current: text(held, "current"), keys: keys, readable: [])
    #expect(syncBegin(database: database, spaceId: space).state == .idle)

    let (mine, theirs) = (plan["mine"] as! Object, plan["theirs"] as! Object)
    let operation = Operation(
        entity: text(mine, "entity"), rowId: text(mine, "row_id"),
        operation: text(mine, "operation"), fields: try written(mine["fields"]!))
    #expect(syncApply(database: database, operation: operation).rowId == text(mine, "row_id"))
    let changes = syncOutgoing(database: database, keyring: keyring, clientVersion: "contract", limit: 10)
        .changes
    try #require(changes.count == 1)
    let change = changes[0]
    #expect(change.protocolVersion == syncProtocol())
    let sent = decryptRow(
        keys: keys, keyId: change.keyId!, spaceId: space, rowId: change.rowId, version: 1,
        ciphertext: change.payload!)
    #expect(try json(sent.opened!) == mine["fields"] as! NSObject)

    let accepted = Answer(
        changeId: change.changeId, kind: .accepted, number: 1, version: 1, keyId: nil, payload: nil,
        code: nil)
    #expect(syncSettle(database: database, keyring: keyring, answers: [accepted]).queued == 0)
    let sealed = encryptRow(
        key: keys[0], spaceId: space, rowId: text(theirs, "row_id"), version: 1,
        plaintext: try written(theirs["record"]!))
    let row = AcceptedChange(
        number: 2, entity: text(theirs, "entity"), rowId: text(theirs, "row_id"), version: 1,
        operation: text(theirs, "operation"), keyId: keys[0].keyId, payload: sealed.sealed,
        protocolVersion: syncProtocol())
    let progress = syncCheckpoint(
        database: database, keyring: keyring, pulled: Pulled(kind: .changes, number: 2, changes: [row]))
    #expect(progress.applied == 2 && progress.problems.isEmpty)

    let rows = try syncRows(database: database, entity: text(mine, "entity")).rows.map {
        ["id": $0.id, "version": $0.version, "record": try json($0.record), "pending": $0.pending]
            as Object
    }
    let entities = syncDigests(database: database).entities
    let digests = entities.map { ["entity": $0.entity, "count": $0.count, "digest": $0.digest] as Object }
    #expect(["rows": rows, "digests": digests] as NSObject == plan["expected"] as! NSObject)
    #expect(syncVerify(database: database, theirs: entities).matches)
    #expect(syncNotices(database: database).notices.isEmpty)

    #expect(syncSignOut(database: database).problems.isEmpty)
    #expect(!FileManager.default.fileExists(atPath: database))
}

/// Apply each vector's operations together, and find every row held, or none, as the contract says.
@Test func operationsAreAppliedAllOrNoneAsTheVectorsSay() throws {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: folder) }
    for (number, vector) in try readVectors("sync/apply-all.jsonl").enumerated() {
        let database = folder.appendingPathComponent("apply-all-\(number).db").path
        _ = syncBegin(database: database, spaceId: text(vector, "space_id"))
        let operations = try (vector["operations"] as! [Object]).map {
            Operation(
                entity: text($0, "entity"), rowId: text($0, "row_id"), operation: text($0, "operation"),
                fields: try written($0["fields"]!))
        }
        let applied = syncApplyAll(database: database, operations: operations)
        let held = syncRows(database: database, entity: text(vector, "entity")).rows.map { $0.id }
        let expected = vector["expected"] as! Object
        let wanted = expected["applied"] as! Object
        #expect(applied.rowIds == (wanted["row_ids"] as? [String] ?? []), "\(text(vector, "name"))")
        #expect(applied.failedAt == (wanted["failed_at"] as? NSNumber)?.uint32Value)
        let codes = (wanted["problems"] as? [Object] ?? []).map { text($0, "code") }
        #expect(applied.problems.map { $0.code } == codes)
        #expect(held == expected["held"] as! [String])
        #expect(Int(syncStatus(database: database).queued) == held.count)
    }
}
