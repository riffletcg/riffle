<!-- A list's lines as a table: each line's count, its card linked to the card's page, its section, and buttons that change its count. -->
<script lang="ts">
  import {resolve} from '$app/paths';
  import type {Game} from '#lib/games.ts';
  import {t} from '#lib/words.ts';
  import type {ResolvedEntry} from 'riffle-core';
  import Badge from '../Badge.svelte';
  import Counter from '../Counter.svelte';
  import Panel from '../Panel.svelte';
  import Scrolling from '../Scrolling.svelte';

  interface Props {
    game: Game;
    entries: ResolvedEntry[];
    /** Called with the line whose count is changed, and by how much. */
    onchange: (line: number, by: number) => void;
  }

  const {game, entries, onchange}: Props = $props();
</script>

<Panel title={t('lists.entries')} id="entries" flush>
  <Scrolling labelledby="entries">
    <table>
      <thead>
        <tr>
          <th scope="col" class="number">{t('lists.count')}</th>
          <th scope="col">{t('set.card')}</th>
          <th scope="col">{t('lists.section')}</th>
          <th scope="col">{t('collection.change')}</th>
        </tr>
      </thead>
      <tbody>
        {#each entries as { entry, item_id } (entry.line)}
          <tr>
            <td class="number">{entry.count}</td>
            <th scope="row">
              {#if item_id}
                <a
                  href={resolve('/[game=game]/card/[item]', {
                    game,
                    item: item_id,
                  })}
                >
                  <bdi>{entry.name}</bdi>
                </a>
              {:else}
                <bdi>{entry.name}</bdi>
                <Badge tone="warning">{t('lists.unmatched')}</Badge>
              {/if}
            </th>
            <td>{entry.section}</td>
            <td class="change">
              <Counter
                name={entry.name}
                count={entry.count}
                removable
                onchange={by => onchange(entry.line, by)}
              />
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </Scrolling>
</Panel>

<style>
  .change {
    white-space: nowrap;
  }
</style>
