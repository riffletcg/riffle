{# A record as JSON text without its empty members, so what a source leaves out is left out. #}
{% macro compact(record) %}cast(json_merge_patch('{}', to_json({{ record }})) as varchar){% endmacro %}

{# A source's language code as a BCP 47 tag; `und` where the source does not say or curation has no tag. #}
{% macro language(speaker, code) %}coalesce((
    select mapped.lang
    from {{ source('curation', 'languages') }} as mapped
    where mapped.source = '{{ speaker }}' and mapped.code = {{ code }}
), 'und'){% endmacro %}

{# A quality gate's threshold, as curation gives it. #}
{% macro threshold(gate) %}{{ var('gates').get(gate, {}).get('threshold', 0) }}{% endmacro %}

{# The owner's space: every row of the private dataset is his. #}
{% macro owner_space() %}riffle_id('owner_space:owner'){% endmacro %}
