-- Validity: every captured rules document gives at least one section. One that gives none
-- has changed its shape past what the reader knows, and is listed with its link alone.
{{ config(meta={'gate': 'document_unread'}) }}
select document_id, source, url
from {{ ref('int_rules__documents') }}
where len(sections) = 0
