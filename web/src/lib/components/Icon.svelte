<!-- A small line drawing beside words, which a screen reader skips: the words say what it means. -->
<script lang="ts" module>
  // Each drawing is one path on a grid of 24, stroked in the text's colour.
  const paths = {
    account:
      'M16 8a4 4 0 1 1-8 0 4 4 0 0 1 8 0ZM4.5 20.5c.8-3.6 3.9-6 7.5-6s6.7 2.4 7.5 6',
    alert: 'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0ZM12 7.5v5M12 16.5h.01',
    arrow: 'M5 12h14M13 6l6 6-6 6',
    cards:
      'M8 3h10a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2ZM3 7v12a2 2 0 0 0 2 2h10',
    chart: 'M6 20v-8M12 20V5M18 20v-5M3 20.5h18',
    check: 'm5 12.5 4.5 4.5L19 7',
    chevron: 'm6 9 6 6 6-6',
    close: 'M6 6l12 12M18 6 6 18',
    code: 'm8 7-5 5 5 5M16 7l5 5-5 5',
    collection:
      'M3 4.5h18v4.5H3ZM5 9v9a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V9M10 13h4',
    data: 'M19 6c0 1.5-3.1 2.75-7 2.75S5 7.5 5 6s3.1-2.75 7-2.75S19 4.5 19 6ZM5 6v12c0 1.5 3.1 2.75 7 2.75s7-1.25 7-2.75V6M5 12c0 1.5 3.1 2.75 7 2.75s7-1.25 7-2.75',
    dot: 'M15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0Z',
    events:
      'M5.5 5h13a2 2 0 0 1 2 2v11.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2ZM3.5 10h17M8 3v4M16 3v4',
    info: 'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0ZM12 11v5M12 7.5h.01',
    lists: 'M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01',
    menu: 'M4 7h16M4 12h16M4 17h16',
    photos:
      'M5 7h2.5L9 4.5h6L16.5 7H19a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2ZM15.5 13a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0Z',
    promises: 'M12 3l7 3v5.5c0 4.5-3 8-7 9.5-4-1.5-7-5-7-9.5V6ZM9 12l2 2 4-4',
    search: 'M17 11a6 6 0 1 1-12 0 6 6 0 0 1 12 0ZM15.5 15.5 20 20',
    sets: 'M12 3 3 7.5l9 4.5 9-4.5ZM3 12l9 4.5 9-4.5M3 16.5 12 21l9-4.5',
    trades: 'M4 8h14M14.5 4.5 18 8l-3.5 3.5M20 16H6M9.5 12.5 6 16l3.5 3.5',
    warning: 'M12 4 2.5 20h19ZM12 10v4M12 17h.01',
  };

  export type IconName = keyof typeof paths;
</script>

<script lang="ts">
  interface Props {
    name: IconName;
    /** The width and height, in pixels. */
    size?: number;
  }

  const {name, size = 20}: Props = $props();
</script>

<svg
  class="icon"
  width={size}
  height={size}
  viewBox="0 0 24 24"
  aria-hidden="true"
  focusable="false"
>
  <path d={paths[name]} />
</svg>

<style>
  .icon {
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.75;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
