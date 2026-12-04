import gts from 'gts/.prettierrc.json' with {type: 'json'};

export default {
  ...gts,
  plugins: ['prettier-plugin-svelte'],
  overrides: [{files: '*.svelte', options: {parser: 'svelte'}}],
};
