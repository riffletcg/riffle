{#
    What every card game shares. A card has at least one face; a face is numbered from 0,
    the front. A game's models call these so that the card tables are made one way.
#}

{# The sides of a card as rows: each of `faces` where the card has several, else the card itself. #}
{% macro faces_of(faces) %}unnest(case when len(coalesce({{ faces }}, [])) > 0 then {{ faces }} else [null] end){% endmacro %}

{# The number of each side `faces_of` gives, in the same order. #}
{% macro face_numbers(faces) %}unnest(range(greatest(len(coalesce({{ faces }}, [])), 1))){% endmacro %}
