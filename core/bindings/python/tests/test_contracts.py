"""Run the contract vectors through the Python binding."""

import json
import os
from pathlib import Path

import riffle_core

CORE = Path(__file__).resolve().parents[3]
CONTRACTS = CORE / "contracts"
SEALED = CORE.parent / "target" / "contracts" / "sealed"


def read_json(path):
    return json.loads((CONTRACTS / path).read_text(encoding="utf-8"))


def read_vectors(path):
    lines = (CONTRACTS / path).read_text(encoding="utf-8").splitlines()
    vectors = [json.loads(line) for line in lines]
    assert vectors, f"no vectors were found in {path}"
    return vectors


def without_stamp(written):
    """Read a result's JSON as the vectors hold it, which is without its stamp."""
    result = json.loads(written)
    assert result.pop("stamp")["core_version"] == riffle_core.version()
    return result


def test_list_text_is_read_as_the_vectors_say():
    """Read each vector's text and compare the result with what the contract expects.

    The results are also written as the core's own JSON, one line each, to the file named
    by ``RIFFLE_CONTRACT_OUT``, to be compared byte for byte with the Rust run's.
    """
    lines = []
    for vector in read_vectors("list-text/vectors.jsonl"):
        read = riffle_core.parse_list(vector["game"], vector["input"])
        assert isinstance(read, riffle_core.ListText)
        lines.append(riffle_core.list_text_to_json(read))
        assert without_stamp(lines[-1]) == vector["expected"], vector["name"]
    out = os.environ.get("RIFFLE_CONTRACT_OUT")
    if out:
        Path(out).write_text("".join(line + "\n" for line in lines), encoding="utf-8")


def test_data_crosses_as_plain_objects():
    """Read a line and find its parts as attributes, with no parsing on this side."""
    read = riffle_core.parse_list("mtg", "4 Lightning Bolt (STA) 42 *F*\n0 Island")
    (entry,) = read.entries
    assert (entry.count, entry.name, entry.set_code, entry.finish) == (4, "Lightning Bolt", "STA", "foil")
    (problem,) = read.problems
    assert (problem.code, problem.severity) == ("list.zero_count", riffle_core.Severity.Warning)
    assert problem.params == {"name": "Island"}


def test_a_boolean_crosses_as_one():
    """Give a search dataset columns that are booleans, and read them back as booleans, not numbers."""
    named = {"game_id": "mtg", "item_id": "lotus"}
    item = riffle_core.TableRow(named | {"name": "Black Lotus", "reserved": True})
    printing = riffle_core.TableRow(named | {"product_id": "lotus-lea-232", "full_art": False})
    (row,) = riffle_core.search_dataset("mtg", None, [item], [printing], []).rows
    assert row.fields["reserved"] is True
    assert row.fields["full_art"] is False


def test_cards_are_recognised_as_the_vectors_say():
    """Load the fixture index from its file and decide each vector's scan against it."""
    index = (CONTRACTS / "recognition" / "fixture.index").read_bytes()
    info = riffle_core.load_index("contract", index)
    assert (info.entries, info.problems) == (7, [])
    modes = {"ask": riffle_core.ScanMode.Ask, "first_match": riffle_core.ScanMode.FirstMatch}
    for vector in read_vectors("recognition/vectors.jsonl"):
        read, session = vector["signals"], vector["settings"]
        signals = riffle_core.Signals(read.get("code"), read.get("number"), read.get("language"))
        locks = (session.get("set_lock"), session.get("language_lock"))
        settings = riffle_core.ScanSettings(modes[session["mode"]], *locks, session["candidates"])
        scan = riffle_core.recognize("contract", vector["fingerprint"], signals, settings)
        assert without_stamp(riffle_core.scan_to_json(scan)) == vector["expected"], vector["name"]
    assert riffle_core.unload_index("contract")


def test_printed_text_is_read_as_the_vectors_say():
    """Read each vector's lines of a card's text into what the game prints."""
    for vector in read_vectors("recognition/printed-text.jsonl"):
        signals = riffle_core.read_printed(vector["game"], vector["lines"])
        read = {"code": signals.code, "number": signals.number, "language": signals.language}
        found = {key: value for key, value in read.items() if value is not None}
        assert found == vector["expected"], vector["name"]


def test_an_index_built_here_is_the_fixture_byte_for_byte():
    """Build the fixture index from its entries and compare it with the file."""
    fixture = read_json("recognition/index.json")
    unread = {"illustration_id": None, "printed_code": None, "printed_number": None}
    entries = [riffle_core.IndexEntry(**(unread | entry)) for entry in fixture["entries"]]
    built = riffle_core.build_index(riffle_core.IndexSpec(**fixture["spec"]), entries)
    assert built.problems == []
    assert built.bytes == (CONTRACTS / "recognition" / "fixture.index").read_bytes()


def open_sealed(function, arguments):
    """Open what a vector seals, through the function it names."""
    if function == "unlock_by_passphrase":
        arguments = arguments | {"kdf_params": riffle_core.KdfParams(**arguments["kdf_params"])}
    if function == "decrypt_row":
        arguments = arguments | {"keys": [riffle_core.SpaceKey(**key) for key in arguments["keys"]]}
    return getattr(riffle_core, function)(**arguments)


def test_what_was_sealed_opens_as_the_vectors_say():
    """Open each vector's sealed form and compare what it gave, or why it gave nothing."""
    for vector in read_vectors("crypto/vectors.jsonl"):
        opened = open_sealed(vector["function"], vector["arguments"])
        expected = vector["expected"]
        assert opened.opened == expected.get("opened"), vector["name"]
        problems = [(problem.code, problem.params) for problem in opened.problems]
        wanted = [(problem["code"], problem.get("params", {})) for problem in expected.get("problems", [])]
        assert problems == wanted, vector["name"]


def sealed_here():
    """Make an account's keys here and seal each of them, as vectors any binding can open."""
    user, space, row, request = (f"{part}, made by python" for part in ("user", "space", "row", "request"))
    account = riffle_core.new_account(user)
    master, keys = account.master_key, account.keys
    of_account = {"user_id": user, "key_id": keys.key_id}

    prf, passphrase = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8", "a passphrase, made by python"
    by_prf = riffle_core.wrap_by_prf(user, keys.key_id, master, prf, "credential")
    by_passphrase = riffle_core.wrap_by_passphrase(user, keys.key_id, master, passphrase)
    parts = ("algorithm", "memory_kib", "iterations", "parallelism", "salt")
    stretch = {part: getattr(by_passphrase.kdf_params, part) for part in parts}
    device = riffle_core.new_device_keys()
    approval = riffle_core.approve_device(user, request, master, device.public_key)
    made = riffle_core.new_space_key(space, master)
    space_key, contents = made.key, '{"sealed_by":"python"}'
    sealed_row = riffle_core.encrypt_row(space_key, space, row, 3, contents)

    sealed = [
        (
            "unlock_by_recovery",
            of_account | {"wrapped": keys.wrapped_by_recovery, "words": account.recovery_words},
            master,
        ),
        (
            "unlock_by_prf",
            of_account | {"wrapped": by_prf.sealed, "prf_output": prf, "credential_id": "credential"},
            master,
        ),
        (
            "unlock_by_passphrase",
            of_account | {"wrapped": by_passphrase.sealed, "kdf_params": stretch, "passphrase": passphrase},
            master,
        ),
        (
            "unlock_by_approval",
            {
                "user_id": user,
                "request_id": request,
                "approval": approval.sealed,
                "device_secret_key": device.secret_key,
            },
            master,
        ),
        (
            "unwrap_space_key",
            {
                "space_id": space,
                "key_id": space_key.key_id,
                "master_key": master,
                "wrapped": made.wrapped_by_master,
            },
            space_key.key,
        ),
        (
            "decrypt_row",
            {
                "keys": [{"key_id": space_key.key_id, "key": space_key.key}],
                "key_id": space_key.key_id,
                "space_id": space,
                "row_id": row,
                "version": 3,
                "ciphertext": sealed_row.sealed,
            },
            contents,
        ),
    ]
    return [
        {"function": function, "arguments": arguments, "expected": {"opened": opened}}
        for function, arguments, opened in sealed
    ]


def test_what_any_binding_sealed_opens_here():
    """Seal an account's keys for the other bindings, and open what every binding sealed."""
    SEALED.mkdir(parents=True, exist_ok=True)
    lines = "".join(json.dumps(vector) + "\n" for vector in sealed_here())
    (SEALED / "python.jsonl").write_text(lines, encoding="utf-8")
    for file in sorted(SEALED.glob("*.jsonl")):
        for line in file.read_text(encoding="utf-8").splitlines():
            vector = json.loads(line)
            function = vector["function"]
            opened = open_sealed(function, vector["arguments"])
            assert opened.opened == vector["expected"]["opened"], f"{function}, sealed in {file.name}"


def test_the_sample_arena_log_is_read_as_the_contract_says():
    """Read the sample log from its bytes and compare the result with the contract's."""
    log = (CONTRACTS / "imports" / "arena" / "sample.log").read_bytes()
    read = riffle_core.parse_arena_log(log)
    assert without_stamp(riffle_core.game_log_to_json(read)) == read_json("imports/arena/sample.json")


def test_a_round_of_sync_goes_as_the_contract_says(tmp_path):
    """Make a row, send it, take the service's answer and another device's row, and sign out."""
    plan = read_json("sync/round.json")
    database, space = str(tmp_path / "round.db"), plan["space_id"]
    keys = [riffle_core.SpaceKey(**key) for key in plan["keyring"]["keys"]]
    keyring = riffle_core.Keyring(plan["keyring"]["current"], keys, [])
    assert riffle_core.sync_begin(database, space).state == riffle_core.SyncState.Idle

    mine, theirs = plan["mine"], plan["theirs"]
    fields = json.dumps(mine["fields"])
    operation = riffle_core.Operation(mine["entity"], mine["row_id"], mine["operation"], fields)
    assert riffle_core.sync_apply(database, operation).row_id == mine["row_id"]
    (change,) = riffle_core.sync_outgoing(database, keyring, "contract", 10).changes
    assert change.protocol_version == riffle_core.sync_protocol()
    sent = riffle_core.decrypt_row(keys, change.key_id, space, change.row_id, 1, change.payload)
    assert json.loads(sent.opened) == mine["fields"]

    accepted = riffle_core.Answer(change.change_id, riffle_core.AnswerKind.Accepted, 1, 1, None, None, None)
    assert riffle_core.sync_settle(database, keyring, [accepted]).queued == 0
    sealed = riffle_core.encrypt_row(keys[0], space, theirs["row_id"], 1, json.dumps(theirs["record"]))
    pulled = riffle_core.Pulled(
        riffle_core.PullKind.Changes,
        2,
        [
            riffle_core.AcceptedChange(
                2,
                theirs["entity"],
                theirs["row_id"],
                1,
                theirs["operation"],
                keys[0].key_id,
                sealed.sealed,
                riffle_core.sync_protocol(),
            )
        ],
    )
    progress = riffle_core.sync_checkpoint(database, keyring, pulled)
    assert (progress.applied, progress.problems) == (2, [])

    rows = [
        {"id": row.id, "version": row.version, "record": json.loads(row.record), "pending": row.pending}
        for row in riffle_core.sync_rows(database, mine["entity"]).rows
    ]
    held = riffle_core.sync_digests(database).entities
    digests = [{"entity": digest.entity, "count": digest.count, "digest": digest.digest} for digest in held]
    assert {"rows": rows, "digests": digests} == plan["expected"]
    assert riffle_core.sync_verify(database, held).matches
    assert riffle_core.sync_notices(database).notices == []

    assert riffle_core.sync_sign_out(database).problems == []
    assert not Path(database).exists()


def test_operations_are_applied_all_or_none_as_the_vectors_say(tmp_path):
    """Apply each vector's operations together, and find every row held, or none, as the contract says."""
    for number, vector in enumerate(read_vectors("sync/apply-all.jsonl")):
        database = str(tmp_path / f"apply-all-{number}.db")
        riffle_core.sync_begin(database, vector["space_id"])
        operations = [
            riffle_core.Operation(
                each["entity"], each["row_id"], each["operation"], json.dumps(each["fields"])
            )
            for each in vector["operations"]
        ]
        applied = riffle_core.sync_apply_all(database, operations)
        held = [row.id for row in riffle_core.sync_rows(database, vector["entity"]).rows]
        expected = vector["expected"]["applied"]
        assert applied.row_ids == expected.get("row_ids", []), vector["name"]
        assert applied.failed_at == expected.get("failed_at"), vector["name"]
        assert [each.code for each in applied.problems] == [
            each["code"] for each in expected.get("problems", [])
        ]
        assert held == vector["expected"]["held"], vector["name"]
        assert riffle_core.sync_status(database).queued == len(held)
