<script lang="ts">
  import Document from '#lib/components/Document.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import {money, t} from '#lib/words.ts';
  import {costOf, currency, months} from './costs.ts';
</script>

<Document
  title="costs.title"
  description="costs.description"
  lead={['costs.intro']}
>
  {#if months.length}
    <h2 id="months">{t('costs.table')}</h2>
    <Scrolling labelledby="months">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('costs.month')}</th>
            <th scope="col">{t('costs.items')}</th>
            <th scope="col" class="number">{t('costs.cost')}</th>
            <th scope="col" class="number">{t('costs.donations')}</th>
            <th scope="col" class="number">{t('costs.difference')}</th>
          </tr>
        </thead>
        <tbody>
          {#each months as each (each.month)}
            <tr>
              <th scope="row">
                {t('costs.monthName', {month: new Date(`${each.month}-01`)})}
              </th>
              <td>
                {#each each.costs as cost (cost.item)}
                  <p>
                    {t('costs.item', {
                      item: cost.item,
                      amount: money(cost.amount, currency),
                    })}
                  </p>
                {/each}
              </td>
              <td class="number">{money(costOf(each), currency)}</td>
              <td class="number">{money(each.donations, currency)}</td>
              <td class="number">
                {money(each.donations - costOf(each), currency)}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  {:else}
    <p>{t('costs.none')}</p>
  {/if}
</Document>
