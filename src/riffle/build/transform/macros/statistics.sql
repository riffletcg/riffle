{# The Wilson score interval at 95 % for successes out of n: its lower and its upper bound. #}
{% macro wilson_low(successes, n) %}case
    when {{ n }} = 0 then null
    when {{ successes }} = 0 then 0.0
    else ({{ successes }} / {{ n }} + 1.959963984540054 ^ 2 / (2 * {{ n }})
        - 1.959963984540054 * sqrt(({{ successes }} / {{ n }}) * (1 - {{ successes }} / {{ n }}) / {{ n }}
            + 1.959963984540054 ^ 2 / (4 * {{ n }} ^ 2)))
        / (1 + 1.959963984540054 ^ 2 / {{ n }})
end{% endmacro %}

{% macro wilson_high(successes, n) %}case
    when {{ n }} = 0 then null
    when {{ successes }} = {{ n }} then 1.0
    else ({{ successes }} / {{ n }} + 1.959963984540054 ^ 2 / (2 * {{ n }})
        + 1.959963984540054 * sqrt(({{ successes }} / {{ n }}) * (1 - {{ successes }} / {{ n }}) / {{ n }}
            + 1.959963984540054 ^ 2 / (4 * {{ n }} ^ 2)))
        / (1 + 1.959963984540054 ^ 2 / {{ n }})
end{% endmacro %}
