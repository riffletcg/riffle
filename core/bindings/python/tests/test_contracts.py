"""Run every contract vector through the Python binding.

Each vector's results are written as the core writes them, compared without their stamps
with the vector's ``expected``, and written to ``target/contracts/python/`` under the
contract file's own path, where they are compared byte for byte with the Rust run's.

The package's stubs say each function's parameters and each record's fields with their
types, so a vector's JSON is built into the binding's own classes from them. That also
holds the stubs to the module they describe.
"""

import ast
import json
import re
from functools import cache
from pathlib import Path

import riffle_core

CORE = Path(__file__).resolve().parents[3]
CONTRACTS = CORE / "contracts"
OUT = CORE.parent / "target" / "contracts"
STUBS = ast.parse(
    Path(riffle_core.__file__).with_name("__init__.pyi").read_text(encoding="utf-8")
)


def parameters(function):
    """Give a stub's non-positional-only parameters, each with its annotation."""
    return [(argument.arg, argument.annotation) for argument in function.args.args]


FUNCTIONS = {
    node.name: parameters(node)
    for node in STUBS.body
    if isinstance(node, ast.FunctionDef)
}
RECORDS = {
    node.name: parameters(method)
    for node in STUBS.body
    if isinstance(node, ast.ClassDef)
    for method in node.body
    if isinstance(method, ast.FunctionDef) and method.name == "__new__"
}
# The fields of each record that have a default, which a vector may leave out.
DEFAULTED = {
    node.name: {each.arg for each in method.args.args[-len(method.args.defaults) :]}
    for node in STUBS.body
    if isinstance(node, ast.ClassDef)
    for method in node.body
    if isinstance(method, ast.FunctionDef)
    and method.name == "__new__"
    and method.args.defaults
}
INDEX_METHODS = {
    method.name: parameters(method)
    for node in STUBS.body
    if isinstance(node, ast.ClassDef) and node.name == "SearchIndex"
    for method in node.body
    if isinstance(method, ast.FunctionDef)
}


def build(annotation, value):
    """Build a value of a stub's annotated type from JSON, or take one already built."""
    match annotation:
        case ast.BinOp(left=kind, op=ast.BitOr(), right=ast.Constant(value=None)):
            return None if value is None else build(kind, value)
        case ast.Subscript(
            value=ast.Name(id="SupportsGetItem"), slice=ast.Tuple(elts=[_, item])
        ):
            return [build(item, each) for each in value or []]
        case ast.Subscript(value=ast.Name(id="dict"), slice=ast.Tuple(elts=[_, item])):
            return {key: build(item, each) for key, each in (value or {}).items()}
        case ast.Name(id=name) if name in RECORDS and isinstance(value, dict):
            return getattr(riffle_core, name)(
                **{
                    field: build(kind, value.get(field))
                    for field, kind in RECORDS[name]
                    if field in value or field not in DEFAULTED.get(name, ())
                }
            )
        case ast.Name(id=name) if hasattr(riffle_core, name) and isinstance(value, str):
            return getattr(
                getattr(riffle_core, name),
                "".join(part.title() for part in value.split("_")),
            )
        case _:
            return value


def call(function, given, index=None):
    """Call a function of the binding with the arguments a vector gives by name.

    With an index that has a method of the function's name, the method is called
    instead.
    """
    host, known = (
        (index, INDEX_METHODS)
        if index is not None and function in INDEX_METHODS
        else (riffle_core, FUNCTIONS)
    )
    arguments = (build(kind, given.get(name)) for name, kind in known[function])
    return getattr(host, function)(*arguments)


def replaced(record, **changes):
    """Make a copy of a record with some of its fields changed."""
    fields = (
        changes.get(field, getattr(record, field))
        for field, _ in RECORDS[type(record).__name__]
    )
    return type(record)(*fields)


def written(result):
    """Write a result through the core's writer for its type."""
    name = re.sub(r"(?<!^)(?=[A-Z])", "_", type(result).__name__).lower()
    text = getattr(riffle_core, f"{name}_to_json")(result)
    if "stamp" in json.loads(text):
        assert json.loads(text)["stamp"]["core_version"] == riffle_core.version()
    return text


def together(results):
    """Write the results of one vector that gives several as one line, a JSON array."""
    return "[" + ",".join(written(result) for result in results) + "]"


def unstamped(line):
    """Read a line of results as the vectors hold it, without each result's stamp."""
    value = json.loads(line)
    for result in value if isinstance(value, list) else [value]:
        if isinstance(result, dict):
            result.pop("stamp", None)
    return value


def read_json(path):
    """Read a contract file that holds one JSON document."""
    return json.loads((CONTRACTS / path).read_text(encoding="utf-8"))


def record(path, lines):
    """Write the lines of results a contract file gave, under the file's own path."""
    out = OUT / "python" / path
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("".join(line + "\n" for line in lines), encoding="utf-8")


def fixture(game):
    """Give a game's fixture release, or an empty one for a game with none."""
    path = CONTRACTS / "fixtures" / f"{game}.json"
    return json.loads(path.read_text(encoding="utf-8")) if path.exists() else {}


def compact(value):
    """Write JSON as the vectors give a row's contents: keys sorted, no whitespace."""
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def read_list(vector):
    """Read a vector's list, with the identifiers a host already holds for its lines."""
    listed = riffle_core.parse_list(vector["game"], vector["input"])
    ids = vector.get("external_ids")
    if ids:
        entries = [
            replaced(entry, external_id=id)
            for entry, id in zip(listed.entries, ids, strict=False)
        ]
        listed = replaced(listed, entries=entries)
    return listed


def resolved(vector, release):
    """Read a vector's list and resolve it against its game's fixture."""
    return call(
        "resolve_list",
        fixture(vector["game"]) | {"list": read_list(vector), "release": release},
    )


def release_of(vector):
    """Give an index of a vector's release and the names and products the function gets.

    The release is the game's fixture, or the tables the vector gives, which an index
    built from them joins: the function is then given the names and products of the
    items the joined dataset names collectible, as a host gives them.
    """
    if "items" in vector:
        index = riffle_core.SearchIndex.from_tables(
            vector["game"], "fixture", *tables(vector)
        )
        dataset = index.dataset()
        collectible = set(dataset.collectible)
        release = {
            "names": [each for each in dataset.names if each.item_id in collectible],
            "products": [
                each for each in dataset.products if each.item_id in collectible
            ],
        }
    else:
        given = fixture(vector["game"])
        release = {
            "names": given.get("names", []),
            "products": given.get("products", []),
        }
        index = build(
            ast.Name(id="SearchIndex"),
            given | {"game": vector["game"], "release": "fixture"},
        )
    return index, release


def resolved_by_index(vector):
    """Resolve a vector's list with the function and with an index of the same release.

    The two must agree.
    """
    index, release = release_of(vector)
    listed = read_list(vector)
    by_index = written(index.resolve_list(listed))
    assert by_index == written(
        call("resolve_list", release | {"list": listed, "release": "fixture"})
    )
    return by_index


def matched(vector):
    """Match a vector's collection by the function and by an index of the same release.

    The two must agree.
    """
    index, release = release_of(vector)
    collection = riffle_core.read_collection(vector["text"], vector.get("currency"))
    by_index = written(index.match_collection(collection))
    given = release | {
        "collection": collection,
        "game": vector["game"],
        "release": "fixture",
    }
    assert by_index == written(call("match_collection", given))
    return by_index


def from_printings(vector):
    """Build a search index from a vector's printings, and give its dataset."""
    arguments = (
        build(kind, vector.get(name)) for name, kind in INDEX_METHODS["from_printings"]
    )
    return written(riffle_core.SearchIndex.from_printings(*arguments).dataset())


def same(vector):
    """Judge whether a vector's two printings, or two holdings, are one."""
    return json.dumps(call(vector["function"], vector))


SCANNED = {
    "match_collection": matched,
    "index_from_printings": from_printings,
    "is_same_printing": same,
    "is_same_holding": same,
}


def checked(vector):
    """Check a vector's list against the format it names, or the one it holds."""
    document = vector["format"]
    if isinstance(document, str):
        document = (CONTRACTS / "format" / "examples" / f"{document}.json").read_text(
            encoding="utf-8"
        )
    else:
        document = compact(document)
    given = {
        "list": resolved(vector, None),
        "format": document,
        "items": fixture(vector["game"]).get("rows"),
    }
    return call("check_list", given | {"market": vector["market"]})


def photographed(vector):
    """Read a vector's picture, given as text, or its card, by the function it names."""
    given = vector | {"name": vector.get("index")}
    if "card" in vector:
        pixels = (CONTRACTS / "recognition" / vector["card"]["pixels"]).read_bytes()
        given["card"] = vector["card"] | {"pixels": pixels}
    else:
        given["picture"] = given["photo"] = vector["picture"].encode()
    return call(vector["function"], given)


def stacked(vector):
    """Count a stack from its start and after each frame."""
    counts = [riffle_core.start_stack(vector["steady_frames"])]
    for frame in vector["frames"]:
        if frame.get("tap"):
            counts.append(riffle_core.tap_frame(counts[-1], frame.get("offered")))
        else:
            counts.append(
                riffle_core.see_frame(counts[-1], frame["card"], frame.get("offered"))
            )
    return together(counts)


def operation(given):
    """Build a vector's operation, with its fields as the text the core reads."""
    return build(ast.Name(id="Operation"), given | {"fields": compact(given["fields"])})


def applied_all(vector, folder):
    """Apply a vector's operations together, then each of its `then` alone.

    The rows of its entity and where the device stands are read after.
    """
    database = str(folder / "apply-all.db")
    riffle_core.sync_sign_out(database)
    riffle_core.sync_begin(database, vector["space_id"])
    operations = [operation(each) for each in vector["operations"]]
    results = [riffle_core.sync_apply_all(database, operations)]
    results.extend(
        riffle_core.sync_apply(database, operation(alone))
        for alone in vector.get("then", [])
    )
    results.append(riffle_core.sync_rows(database, vector["entity"]))
    results.append(riffle_core.sync_status(database))
    riffle_core.sync_sign_out(database)
    return together(results)


IMPORT_KINDS = ("imports", "import_rows", "ledger_transactions", "holdings")


def imported(vector, folder):
    """Run a vector's collection import steps on their own database, then read the rows.

    Each step after the first acts on the import the first step made. Each step is taken
    twice, on two databases: by the function and through an index of the same release,
    which must agree. A step that names no release is matched against none. The function
    is given the release without the items a step leaves out, where the index is given
    their ids.
    """
    databases = [str(folder / "imports.db"), str(folder / "imports-index.db")]
    for database in databases:
        riffle_core.sync_sign_out(database)
        opened = call(
            "scan_open", vector | {"database": database, "at": vector["steps"][0]["at"]}
        )
        assert opened.problems == []
    index, release = release_of(vector)
    nothing = riffle_core.SearchIndex(vector["game"], None, [], [], [])
    results, import_id = [], None
    for step in vector["steps"]:
        left_out = step.get("left_out", [])
        named = {
            kind: [
                each
                for each in rows
                if step.get("release") and field(each, "item_id") not in left_out
            ]
            for kind, rows in release.items()
        }
        given = vector | named | {"left_out": left_out} | step
        given |= {"import_id": import_id}
        result = call(step["function"], given | {"database": databases[0]})
        again = call(
            step["function"],
            given | {"database": databases[1]},
            index if step.get("release") else nothing,
        )
        assert written(again) == written(result)
        import_id = import_id or getattr(result, "import_id", None)
        results.append(result)
    rows = [
        [riffle_core.sync_rows(database, entity) for entity in IMPORT_KINDS]
        for database in databases
    ]
    assert [written(each) for each in rows[1]] == [written(each) for each in rows[0]]
    for database in databases:
        riffle_core.sync_sign_out(database)
    return together(results + rows[0])


def field(row, name):
    """Read a field of a release's row, as its JSON or as built."""
    return row[name] if isinstance(row, dict) else getattr(row, name)


def tables(vector):
    """Build the rows of a vector's items, printings, and names tables."""
    table_row = ast.Name(id="TableRow")
    return (
        [build(table_row, row) for row in vector[key]]
        for key in ("items", "printings", "names")
    )


def joined(vector):
    """Join a vector's tables with the one-shot function and with an index of them.

    The two must agree.
    """
    plain = written(call("search_dataset", vector))
    index = riffle_core.SearchIndex.from_tables(vector["game"], None, *tables(vector))
    assert written(index.dataset()) == plain
    return plain


NAMES = {
    "fold": ("fold_name", "name"),
    "seed": ("seed_name", "name"),
    "handle": ("normalize_handle", "handle"),
}
PHOTOS = {"fingerprint_picture": "method", "read_photo": "name"}


@cache
def search_index(game):
    """Build a game's search index from its fixture, once for all its search vectors."""
    return build(ast.Name(id="SearchIndex"), fixture(game) | {"game": game})


def searched(vector):
    """Answer a search vector with the game's index and with the one-shot search.

    The two must agree.
    """
    by_index = written(search_index(vector["game"]).search(vector["query"]))
    given = {
        "game": vector["game"],
        "text": vector["query"],
        "rows": fixture(vector["game"]).get("rows"),
    }
    assert by_index == written(call("search", given))
    return by_index


def ordered(vector):
    """Order a vector's items with the one-shot function and with an index of them.

    The two must agree.
    """
    items = vector["items"]
    index = build(
        ast.Name(id="SearchIndex"),
        {
            "game": "mtg",
            "rows": [{"id": item["id"], "fields": {}} for item in items],
            "names": [{"item_id": item["id"], "name": item["name"]} for item in items],
        },
    )
    plain = written(call("order_items", vector))
    assert (
        written(index.order_items(vector.get("asked"), [item["id"] for item in items]))
        == plain
    )
    return plain


WEIGHED = {"expected_win_rate", "resampled_matchups"}


def weighed(vector):
    """Weigh a vector's matches, resampled once, against each field.

    Each weight must agree with the one-shot function's.
    """
    resampled = build(ast.Name(id="ResampledMatchups"), vector)
    shares = dict(FUNCTIONS["expected_win_rate"])["field"]
    results = []
    for field in vector.get("fields") or [vector["field"]]:
        result = resampled.expected_win_rate(build(shares, field))
        assert written(result) == written(
            call("expected_win_rate", vector | {"field": field})
        )
        results.append(result)
    return together(results) if "fields" in vector else written(results[0])


def paired(vector):
    """Answer a pairings vector; standings and pairing read the game's own scoring."""
    given = {"draft_playoff": False, **vector}
    if "seed" in vector:
        given["scoring"] = riffle_core.scoring(vector["game"]).scoring
    return call(vector["function"], given)


def answers(folder):
    """Give each vector file, and how each of its vectors is answered.

    Each answer is its line of results.
    """
    return {
        "crypto/vectors.jsonl": lambda vector: written(
            call(vector["function"], vector["arguments"])
        ),
        "format/vectors.jsonl": lambda vector: written(checked(vector)),
        "list-text/resolve.jsonl": resolved_by_index,
        "list-text/vectors.jsonl": lambda vector: written(
            riffle_core.parse_list(vector["game"], vector["input"])
        ),
        "math/vectors.jsonl": lambda vector: (
            weighed(vector)
            if vector["function"] in WEIGHED
            else written(call(vector["function"], vector))
        ),
        "measures/vectors.jsonl": lambda vector: written(
            call(vector["function"], vector)
        ),
        "messages/vectors.jsonl": lambda vector: json.dumps(
            call("message", vector), ensure_ascii=False
        ),
        "names/vectors.jsonl": lambda vector: written(
            call(NAMES[vector["form"]][0], {NAMES[vector["form"]][1]: vector["input"]})
        ),
        "pairings/vectors.jsonl": lambda vector: written(paired(vector)),
        "query/check.jsonl": lambda vector: written(
            riffle_core.check_query(vector["game"], vector["query"])
        ),
        "query/dataset.jsonl": joined,
        "query/order.jsonl": ordered,
        "query/text.jsonl": lambda vector: written(call("search_text", vector)),
        "query/vectors.jsonl": searched,
        "recognition/calibration.jsonl": lambda vector: written(
            call("calibrate", vector)
        ),
        "recognition/photos.jsonl": lambda vector: written(photographed(vector)),
        "recognition/printed-text.jsonl": lambda vector: written(
            call("read_printed", vector)
        ),
        "recognition/stack.jsonl": stacked,
        "recognition/vectors.jsonl": lambda vector: written(
            call("recognize", vector | {"name": "contract"})
        ),
        "scan/imports.jsonl": lambda vector: imported(vector, folder),
        "scan/vectors.jsonl": lambda vector: SCANNED.get(
            vector["function"], lambda each: written(call(each["function"], each))
        )(vector),
        "sync/apply-all.jsonl": lambda vector: applied_all(vector, folder),
    }


def test_every_vector_file_gives_the_results_it_expects(tmp_path):
    """Answer each vector in every file and compare the answer with what it expects."""
    table = answers(tmp_path)
    assert sorted(table) == sorted(
        str(path.relative_to(CONTRACTS)) for path in CONTRACTS.rglob("*.jsonl")
    )
    opened = riffle_core.open_index(
        "contract", str(CONTRACTS / "recognition" / "fixture.index")
    )
    loaded = riffle_core.load_index(
        "fixture", (CONTRACTS / "recognition" / "fixture.index").read_bytes()
    )
    assert (opened.entries, opened.problems) == (7, [])
    assert written(opened) == written(loaded)
    for path, answer in table.items():
        vectors = [
            json.loads(line)
            for line in (CONTRACTS / path).read_text(encoding="utf-8").splitlines()
        ]
        lines = [answer(vector) for vector in vectors]
        record(path, lines)
        for vector, line in zip(vectors, lines, strict=True):
            assert unstamped(line) == vector["expected"], f"{path}: {vector['name']}"
    assert riffle_core.unload_index("contract")
    assert riffle_core.unload_index("fixture")


def test_data_crosses_as_plain_objects():
    """Read a line and find its parts as attributes, with no parsing on this side."""
    read = riffle_core.parse_list("mtg", "4 Lightning Bolt (STA) 42 *F*\n0 Island")
    (entry,) = read.entries
    assert (entry.count, entry.name, entry.set_code, entry.finish) == (
        4,
        "Lightning Bolt",
        "STA",
        "foil",
    )
    (problem,) = read.problems
    assert (problem.code, problem.severity) == (
        "list.zero_count",
        riffle_core.Severity.Warning,
    )
    assert problem.params == {"name": "Island"}


def test_a_boolean_crosses_as_one():
    """Give a search dataset boolean columns, and read them back.

    They come back as booleans, not numbers.
    """
    named = {"game_id": "mtg", "item_id": "lotus"}
    item = riffle_core.TableRow(named | {"name": "Black Lotus", "reserved": True})
    printing = riffle_core.TableRow(
        named | {"product_id": "lotus-lea-232", "full_art": False}
    )
    (row,) = riffle_core.search_dataset("mtg", None, [item], [printing], []).rows
    assert row.fields["reserved"] is True
    assert row.fields["full_art"] is False


def test_an_index_built_here_is_the_fixture_byte_for_byte():
    """Build the fixture index from its entries and compare it with the file."""
    built = call("build_index", read_json("recognition/index.json"))
    assert built.problems == []
    assert built.bytes == (CONTRACTS / "recognition" / "fixture.index").read_bytes()
    record("recognition/index.json", [written(built)])


def test_the_sample_arena_log_is_read_as_the_contract_says():
    """Read the sample log from its bytes and compare the result with the contract's."""
    log = (CONTRACTS / "imports" / "arena" / "sample.log").read_bytes()
    line = written(riffle_core.parse_arena_log(log))
    record("imports/arena/sample.json", [line])
    assert unstamped(line) == read_json("imports/arena/sample.json")


def sealed_here():
    """Make an account's keys here and seal each, as vectors any binding can open."""
    user, space, row, request = (
        f"{part}, made by python" for part in ("user", "space", "row", "request")
    )
    account = riffle_core.new_account(user)
    master, keys = account.master_key, account.keys
    of_account = {"user_id": user, "key_id": keys.key_id}

    prf, passphrase = (
        "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8",
        "a passphrase, made by python",
    )
    by_prf = riffle_core.wrap_by_prf(user, keys.key_id, master, prf, "credential")
    by_passphrase = riffle_core.wrap_by_passphrase(
        user, keys.key_id, master, passphrase
    )
    device = riffle_core.new_device_keys()
    approval = riffle_core.approve_device(user, request, master, device.public_key)
    made = riffle_core.new_space_key(space, master)
    space_key, contents = made.key, '{"sealed_by":"python"}'
    sealed_row = riffle_core.encrypt_row(space_key, space, row, 3, contents)
    for result in (account, by_prf, by_passphrase, device, approval, made, sealed_row):
        written(result)

    sealed = [
        (
            "unlock_by_recovery",
            {"wrapped": keys.wrapped_by_recovery, "words": account.recovery_words},
            master,
        ),
        (
            "unlock_by_prf",
            {
                "wrapped": by_prf.sealed,
                "prf_output": prf,
                "credential_id": "credential",
            },
            master,
        ),
        (
            "unlock_by_passphrase",
            {
                "wrapped": by_passphrase.sealed,
                "kdf_params": json.loads(written(by_passphrase))["kdf_params"],
                "passphrase": passphrase,
            },
            master,
        ),
    ]
    sealed = [
        (function, of_account | given, opened) for function, given, opened in sealed
    ] + [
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
    """Seal an account's keys for other bindings, and open what every binding sealed."""
    folder = OUT / "sealed"
    folder.mkdir(parents=True, exist_ok=True)
    lines = "".join(json.dumps(vector) + "\n" for vector in sealed_here())
    (folder / "python.jsonl").write_text(lines, encoding="utf-8")
    for file in sorted(folder.glob("*.jsonl")):
        for line in file.read_text(encoding="utf-8").splitlines():
            vector = json.loads(line)
            function = vector["function"]
            opened = call(function, vector["arguments"])
            assert opened.opened == vector["expected"]["opened"], (
                f"{function}, sealed in {file.name}"
            )


def the_one_change(database, keyring, space, fields):
    """Give the id of the one change waiting to be sent.

    Check first that it carries the row as it stands.
    """
    outgoing = riffle_core.sync_outgoing(database, keyring, "contract", 10)
    written(outgoing)
    (change,) = outgoing.changes
    assert change.protocol_version == riffle_core.sync_protocol()
    version = (change.base_version or 0) + 1
    sent = riffle_core.decrypt_row(
        keyring.keys, change.key_id, space, change.row_id, version, change.payload
    )
    assert json.loads(sent.opened) == fields
    return change.change_id


def test_a_round_of_sync_goes_as_the_contract_says(tmp_path):
    """Make a row, send it, and take another device's row.

    Then have an edit refused, rotate the key, and sign out.
    """
    plan = read_json("sync/round.json")
    database, space = str(tmp_path / "round.db"), plan["space_id"]
    keyring = build(ast.Name(id="Keyring"), plan["keyring"])
    mine, theirs, edit = plan["mine"], plan["theirs"], plan["edit"]

    def answer(change_id, kind, number=None, version=None, code=None):
        given = {
            "change_id": change_id,
            "kind": kind,
            "number": number,
            "version": version,
            "code": code,
        }
        return build(ast.Name(id="Answer"), given)

    results = [
        riffle_core.sync_begin(database, space),
        riffle_core.sync_apply(database, operation(mine)),
    ]
    sent = the_one_change(database, keyring, space, mine["fields"])
    results.append(
        riffle_core.sync_settle(database, keyring, [answer(sent, "accepted", 1, 1)])
    )

    key = keyring.keys[0]
    sealed = riffle_core.encrypt_row(
        key, space, theirs["row_id"], 1, compact(theirs["record"])
    )
    change = theirs | {
        "number": 2,
        "version": 1,
        "key_id": key.key_id,
        "payload": sealed.sealed,
    }
    change["protocol_version"] = riffle_core.sync_protocol()
    pulled = build(
        ast.Name(id="Pulled"), {"kind": "changes", "number": 2, "changes": [change]}
    )
    results.append(riffle_core.sync_checkpoint(database, keyring, pulled))

    results.append(riffle_core.sync_apply(database, operation(edit)))
    sent = the_one_change(database, keyring, space, mine["fields"] | edit["fields"])
    results.append(
        riffle_core.sync_settle(
            database, keyring, [answer(sent, "refused", code=edit["refused"])]
        )
    )
    notices = riffle_core.sync_notices(database)
    (notice,) = notices.notices
    results += [notices, riffle_core.sync_dismiss(database, notice.id)]

    results.append(riffle_core.sync_rows(database, mine["entity"]))
    digests = riffle_core.sync_digests(database)
    results += [digests, riffle_core.sync_verify(database, digests.entities)]

    rotated = replaced(
        keyring,
        current=plan["rotated"]["key_id"],
        keys=[*keyring.keys, build(ast.Name(id="SpaceKey"), plan["rotated"])],
    )
    results.append(riffle_core.sync_reseal(database, rotated))
    results.append(riffle_core.sync_sign_out(database))
    assert not Path(database).exists()

    lines = [written(result) for result in results]
    record("sync/round.json", lines)
    assert [unstamped(line) for line in lines] == plan["expected"]
