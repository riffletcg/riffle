import type {HandleClientError} from '@sveltejs/kit/hooks';
import {errorReference} from '#lib/problems.ts';

/**
 * Gives an error the browser did not expect a short reference the error page
 * shows, and writes it to the browser's console, which only the reader sees.
 * Nothing is sent anywhere.
 */
export const handleError: HandleClientError = ({kind, error}) => {
  if (kind !== 'unknown') {
    return;
  }
  const reference = errorReference();
  console.error(reference, error);
  return {reference};
};
