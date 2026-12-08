{#
    What every game's rules share. A publisher's rules documents are read the same way
    whoever publishes them (src/riffle/sources/rulebook.py), and a game's editions of its
    rules are dated the same way whatever names them, so a publisher's staging model and a
    game's documents, sections, glossary, and editions are made by these.
#}

{# A publisher's rules documents, a capture a row, with the day each says it takes effect. #}
{% macro staged_documents(publisher) %}
select
    capture_feed,
    capture_stamp,
    capture_at,
    capture_sha256,
    '{{ publisher }}' as source,
    url,
    form,
    cast(try_strptime(effective, ['%B %d, %Y', '%d %B %Y', '%Y-%m-%d']) as date) as effective_from,
    version,
    sections,
    terms
from {{ source(publisher, 'documents__v1') }}
{% endmacro %}

{# The id of the edition of a game's rules that holds from a day. #}
{% macro edition_id(game, day) %}riffle_id('{{ game }}_edition:' || cast({{ day }} as varchar)){% endmacro %}

{#
    The editions of a game's rules, one for each day of `documents`, which has `capture_at`,
    `document` (the day it holds from), and `title`, and may have `basis` and `document_id`.
    An edition holds until the next one does, and was learned when the first capture that
    held it was made. Each day has one row of `documents`.
#}
{% macro rules_editions(documents, game, kind='points_update', basis="'announced'", document_id='cast(null as varchar)') %}
select
    {{ edition_id(game, 'document') }} as edition_id,
    '{{ game }}' as game_id,
    '{{ kind }}' as kind,
    any_value(title) as name,
    document as valid_from,
    lead(document) over (order by document) as valid_to,
    any_value({{ basis }}) as valid_from_basis,
    any_value({{ document_id }}) as document_id,
    min(capture_at) as recorded_at,
    min(capture_at) as updated_at
from {{ documents }}
group by document
{% endmacro %}

{# The versions of a game's rules documents, each read from the newest capture that holds it. #}
{% macro rules_documents(game) %}
select * from {{ ref('int_rules__documents') }} where game_id = '{{ game }}'
{% endmacro %}

{#
    A game's rules documents. A version of the comprehensive rules is an edition of the
    game's rules from the day it holds. The build holds a document's text wherever its file
    gives it, so `text_released` says whether there is text to release; a release keeps it
    only where the source's row in the rights register allows (src/riffle/releases/texts.py).
#}
{% macro game_documents(game) %}
select
    document_id,
    game_id,
    kind,
    title,
    version,
    case when kind = 'comprehensive_rules' then {{ edition_id(game, 'holds_from') }} end as edition_id,
    published_at,
    effective_from,
    url,
    capture_sha256,
    form = 'text' as text_released,
    source,
    updated_at
from ({{ rules_documents(game) }})
{% endmacro %}

{# The sections of a game's rules documents, by each document's own numbering. #}
{% macro game_document_sections(game) %}
select
    document_id,
    section.section,
    game_id,
    coalesce(section.heading, '') as heading,
    section.text,
    cast(null as varchar) as spoken_text,
    section.position,
    updated_at
from (select document_id, game_id, updated_at, unnest(sections) as section from ({{ rules_documents(game) }}))
{% endmacro %}

{#
    The terms of a game's rules documents' glossaries, each with the section that defines it:
    the rule its definition first cites, where the document has that section, or else the
    first section whose heading is the term. A term is a keyword when that section is one of
    `keyword_sections`, the parts of the game's rules that define its keywords, or a part of
    one.
#}
{% macro game_glossary_terms(game, keyword_sections=[]) %}
with terms as (
    select document_id, game_id, updated_at, unnest(terms) as entry
    from ({{ rules_documents(game) }})
),

sections as (
    select document_id, section, heading, position from {{ ref(game ~ '__document_sections') }}
),

headed as (
    select document_id, lower(heading) as heading, arg_min(section, position) as section
    from sections
    where heading <> ''
    group by document_id, lower(heading)
),

defined as (
    select
        terms.document_id,
        terms.entry.term as term,
        terms.game_id,
        coalesce(cited.section, headed.section) as section,
        terms.entry.text as text,
        terms.updated_at
    from terms
    left join sections as cited
        on cited.document_id = terms.document_id
        and cited.section = regexp_extract(terms.entry.text, '\brules? (\d+(?:\.\d+)*[a-z]?)', 1)
    left join headed
        on headed.document_id = terms.document_id
        and headed.heading = lower(terms.entry.term)
)

select
    document_id,
    term,
    game_id,
    section,
    {% if keyword_sections -%}
    coalesce(
        {%- for part in keyword_sections %}
        {{ 'or ' if not loop.first }}section = '{{ part }}' or starts_with(section, '{{ part }}.')
        {%- endfor %},
        false
    )
    {%- else -%}
    false
    {%- endif %} as keyword,
    text,
    updated_at
from defined
{% endmacro %}

{#
    The editions of a game's rules, one for each day a version of its comprehensive rules
    holds from: the day it says it takes effect, announced, or else the day it was first
    captured, observed. Of two versions that hold from one day, the newer names the edition.
#}
{% macro game_rules_editions(game) %}
with documents as (
    select
        first_at as capture_at,
        holds_from as document,
        title || ' ' || version as title,
        case when effective_from is null then 'observed' else 'announced' end as basis,
        document_id
    from ({{ rules_documents(game) }})
    where kind = 'comprehensive_rules'
    qualify row_number() over (partition by holds_from order by published_at desc, version desc) = 1
)

{{ rules_editions('documents', game, kind='core_rules', basis='basis', document_id='document_id') }}
{% endmacro %}
