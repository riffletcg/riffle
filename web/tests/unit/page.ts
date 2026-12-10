/** The page state the site's words read, standing in for `$app/state`: each message is its key, then its values. */
export const page = {
  data: {
    messages: {
      text: (key: string, values?: Record<string, unknown>) =>
        `${key}${values ? ` ${JSON.stringify(values)}` : ''}`,
    },
  },
};
