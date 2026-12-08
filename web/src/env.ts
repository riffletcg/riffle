import {defineEnvVars} from '@sveltejs/kit/env';

/** The variables the Worker reads when it starts. */
export const variables = defineEnvVars({
  PSEUDO_LOCALES: {
    description:
      'Set to 1 to offer the two made-up test languages. Never set in production.',
    schema: value => value === '1',
  },
  SERVICE_ORIGIN: {
    description:
      'The origin the Worker reaches the service at, set in wrangler.jsonc. A Worker answering at a loopback address reaches http://localhost:8790 instead.',
    schema: value => value && new URL(value).origin,
  },
  // Riffle's designated agent for copyright notices, as registered with the
  // US Copyright Office (17 U.S.C. 512(c)(2)). The content policy names the
  // agent once all three are set; its email is the legal mailbox.
  DMCA_AGENT_NAME: {
    description: "The designated copyright agent's name.",
    schema: value => value || undefined,
  },
  DMCA_AGENT_ADDRESS: {
    description: "The designated copyright agent's postal address.",
    schema: value => value || undefined,
  },
  DMCA_AGENT_PHONE: {
    description: "The designated copyright agent's phone number.",
    schema: value => value || undefined,
  },
});
