/**
 * How a body of unknown length goes into the bucket: in parts, as it arrives,
 * so a file far larger than the Worker's memory passes through it.
 */

/**
 * The size of every part but the last. A bucket takes parts of one size, of
 * five mebibytes at least. This size keeps a file of several hundred megabytes
 * to a few dozen requests, and two parts of it fit in memory many times over.
 */
export const PART = 16 * 1024 * 1024;

export interface Stored {
  size: number;
}

interface Part {
  partNumber: number;
  etag: string;
}

interface Upload {
  uploadPart(partNumber: number, value: Blob): Promise<Part>;
  complete(parts: Part[]): Promise<Stored>;
  abort(): Promise<void>;
}

/** What of a bucket the storing needs. An R2 bucket is one. */
export interface Bucket {
  put(key: string, value: Blob): Promise<Stored | null>;
  createMultipartUpload(key: string): Promise<Upload>;
}

/** Return what a put kept. A put with no condition on it always keeps. */
export function sure<T>(kept: T | null): T {
  if (kept === null) {
    throw new Error('the bucket kept nothing');
  }
  return kept;
}

/**
 * Keep a body under a key, holding no more of it at once than one part.
 *
 * A body shorter than a part is put whole. Nothing is kept under the key
 * unless the body ended as a whole body does.
 */
export async function parted(
  bucket: Bucket,
  key: string,
  body: AsyncIterable<Uint8Array>,
  part = PART,
): Promise<Stored> {
  let upload: Upload | null = null;
  const sent: Part[] = [];
  let held: Uint8Array[] = [];
  let size = 0;
  try {
    for await (const chunk of body) {
      let rest = chunk;
      while (size + rest.byteLength >= part) {
        const fits = part - size;
        held.push(rest.subarray(0, fits));
        rest = rest.subarray(fits);
        upload ??= await bucket.createMultipartUpload(key);
        sent.push(await upload.uploadPart(sent.length + 1, new Blob(held)));
        held = [];
        size = 0;
      }
      held.push(rest);
      size += rest.byteLength;
    }
    if (upload === null) {
      return sure(await bucket.put(key, new Blob(held)));
    }
    if (size > 0) {
      sent.push(await upload.uploadPart(sent.length + 1, new Blob(held)));
    }
    return await upload.complete(sent);
  } catch (e) {
    await upload?.abort();
    throw e;
  }
}
