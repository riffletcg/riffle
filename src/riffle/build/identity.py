"""Riffle's ids: a UUIDv5 of a fixed namespace and a seed, the same everywhere, forever.

A seed is ``<scheme>:<value>``: the name of an identifier scheme, such as
``scryfall_oracle``, and that scheme's own identifier for the row. Only the catalog
build derives ids; everything else looks them up in the catalog's table of external ids.

The id is computed in two places that must give one answer: ``derive`` here, and the
function ``riffle_id(seed)`` that ``register`` gives a DuckDB database, which the models
call. The DuckDB function is written in SQL, since DuckDB registers a Python function
only where numpy is installed; the tests hold the two to the same answers.

A seed that holds a printed name holds it normalised, as the core's ``seed_name`` does:
compatibility forms folded, case folded, everything but letters, digits, and spaces
taken out, and runs of spaces made one. ``seed_name(name)`` does the same in SQL for
every name whose characters NFC and lower case fold as NFKC and case folding do, and
``seed_name_doubtful(name)`` says whether a name has one of the characters they fold
otherwise (sharp s, long s, final sigma, micro, dotted I, and the blocks of
compatibility forms), so the build can refuse to mint an id from it.
"""

import uuid

import duckdb

NAMESPACE = uuid.UUID("342dbddf-684c-583b-ac93-fd7c00cca17c")
"""``uuid5(NAMESPACE_URL, "https://github.com/keltzbm/riffle")``. It names the
repository's first home and is a constant, not an address: changing it would change
every id."""

# A UUIDv5 is the first sixteen bytes of the SHA-1 of the namespace's bytes and the
# name, with the version put in the seventh byte and the variant in the ninth. In
# hexadecimal that is character 13 set to 5, and character 17 set to 8, 9, a, or b by
# its low two bits.
_FUNCTION = f"""
create or replace macro riffle_id(seed) as (
    with hashed as materialized (
        select sha1(from_hex('{NAMESPACE.hex}') || encode(seed)) as digest
    )
    select
        digest[1:8] || '-' || digest[9:12] || '-5' || digest[14:16] || '-'
        || '89ab'[(strpos('0123456789abcdef', digest[17]) - 1) % 4 + 1] || digest[18:20]
        || '-' || digest[21:32]
    from hashed
)
"""


_NAME = r"""
create or replace macro seed_name(name) as trim(regexp_replace(
    regexp_replace(lower(nfc_normalize(name)), '[^\p{L}\p{N}\s]', '', 'g'),
    '\s+', ' ', 'g'
));
create or replace macro seed_name_doubtful(name) as regexp_matches(
    name, '[\x{00DF}\x{1E9E}\x{017F}'
    '\x{03C2}\x{00B5}\x{0130}\x{2070}-\x{218F}\x{2460}-\x{24FF}\x{3000}-\x{303F}\x{FB00}-\x{FB4F}'
    '\x{FF00}-\x{FFEF}]');
"""


def seed(scheme: str, value: str) -> str:
    """Return what an id is derived from: the identifier scheme and its identifier."""
    return f"{scheme}:{value}"


def derive(scheme: str, value: str) -> str:
    """Return the Riffle id of the row a scheme knows by an identifier, as UUID text."""
    return str(uuid.uuid5(NAMESPACE, seed(scheme, value)))


def register(database: duckdb.DuckDBPyConnection) -> None:
    """Give a database ``riffle_id(seed)`` and the two ``seed_name`` functions.

    Those are ``seed_name(name)`` and ``seed_name_doubtful(name)``.
    """
    database.execute(_FUNCTION)
    database.execute(_NAME)
