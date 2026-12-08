/**
 * Offers the person a file to keep. Nothing is saved unless they keep it: the
 * companion itself writes no file of their games.
 */
export function download(name: string, text: string, type: string): void {
  const link = document.createElement('a');
  link.href = URL.createObjectURL(new Blob([text], {type}));
  link.download = name;
  link.click();
  // The browser reads the file after the click returns, so it is let go of later.
  setTimeout(() => URL.revokeObjectURL(link.href), 0);
}
