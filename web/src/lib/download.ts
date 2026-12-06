/** Hands the person a file made in the browser, as a download. */
export function download(content: string, file: string, type: string) {
  const link = document.createElement('a');
  link.href = URL.createObjectURL(new Blob([content], {type}));
  link.download = file;
  link.click();
  URL.revokeObjectURL(link.href);
}
