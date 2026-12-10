-- Each list's archetype, as the release labels it and by the method that labelled it. A list
-- the release labels with none has no row; a release from before archetypes loads none.

CREATE TABLE archetypes (
    release text NOT NULL,
    game_id text NOT NULL,
    list_id text NOT NULL,
    event_id text NOT NULL,
    archetype text NOT NULL,
    method text NOT NULL,
    method_version text NOT NULL,
    PRIMARY KEY (release, list_id)
) PARTITION BY LIST (release);

SELECT kernel.release_table('metagame', 'archetypes');
