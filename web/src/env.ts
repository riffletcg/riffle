import {defineEnvVars} from '@sveltejs/kit/env';

/** The variables the Worker reads when it starts. */
export const variables = defineEnvVars({
  PSEUDO_LOCALES: {
    description:
      'Set to 1 to offer the two made-up test languages. Never set in production.',
    schema: value => value === '1',
  },
});
