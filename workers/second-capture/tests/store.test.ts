import {expect, test} from 'vitest';

import {type Bucket, parted} from '../src/store.ts';

const MIB = 1024 * 1024;

/** A bucket that keeps sizes only, and notes how much was held at each part. */
class Sizes implements Bucket {
  parts: number[] = [];
  whole: number | null = null;
  ended = '';
  /** At each part: the bytes that had arrived and were not yet handed over. */
  held: number[] = [];
  arrived = 0;

  async put(_key: string, value: Blob) {
    this.whole = value.size;
    return {size: value.size};
  }

  async createMultipartUpload() {
    return {
      uploadPart: async (partNumber: number, value: Blob) => {
        const before = this.parts.reduce((sum, size) => sum + size, 0);
        this.held.push(this.arrived - before);
        this.parts.push(value.size);
        return {partNumber, etag: `${partNumber}`};
      },
      complete: async (parts: {partNumber: number}[]) => {
        this.ended = `complete ${parts.map(part => part.partNumber)}`;
        return {size: this.parts.reduce((sum, size) => sum + size, 0)};
      },
      abort: async () => {
        this.ended = 'abort';
      },
    };
  }

  /** Serve a body in chunks made one at a time, breaking off where told. */
  async *body(bytes: number, chunk: number, breaks = Infinity) {
    const piece = new Uint8Array(chunk);
    for (let sent = 0; sent < bytes; sent += chunk) {
      if (sent >= breaks) {
        throw new Error('the connection was reset');
      }
      this.arrived += Math.min(chunk, bytes - sent);
      yield piece.subarray(0, Math.min(chunk, bytes - sent));
    }
  }
}

test('a body of several hundred megabytes passes through with no more than a part of it held', async () => {
  const bucket = new Sizes();
  const part = 16 * MIB;
  const kept = await parted(bucket, 'key', bucket.body(300 * MIB + 5, MIB));
  expect(kept.size).toBe(300 * MIB + 5);
  expect(bucket.parts.length).toBe(19);
  expect(bucket.parts.slice(0, 18).every(size => size === part)).toBe(true);
  expect(bucket.parts[18]).toBe(12 * MIB + 5);
  expect(Math.max(...bucket.held)).toBeLessThanOrEqual(part + MIB);
  expect(bucket.ended).toBe(
    `complete ${[...Array(19).keys()].map(n => n + 1)}`,
  );
});

test('a body shorter than a part is put whole, with no parts', async () => {
  const bucket = new Sizes();
  const kept = await parted(bucket, 'key', bucket.body(1000, 300), 4096);
  expect([kept.size, bucket.whole, bucket.parts]).toEqual([1000, 1000, []]);
  const empty = new Sizes();
  expect((await parted(empty, 'key', empty.body(0, 1))).size).toBe(0);
});

test('a body that ends on a part has no empty part after it, and a chunk may span several', async () => {
  const bucket = new Sizes();
  const kept = await parted(bucket, 'key', bucket.body(3000, 2500), 1000);
  expect([kept.size, bucket.parts]).toEqual([3000, [1000, 1000, 1000]]);
});

test('a body that breaks off is given up, so nothing is kept under its key', async () => {
  const bucket = new Sizes();
  const broken = bucket.body(5000, 500, 2500);
  await expect(parted(bucket, 'key', broken, 1000)).rejects.toThrow(
    'the connection was reset',
  );
  expect([bucket.ended, bucket.whole]).toEqual(['abort', null]);
});
