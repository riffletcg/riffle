/** A WebAssembly module the build hands the Worker compiled. */
declare module '*.wasm?module' {
  const module: WebAssembly.Module;
  export default module;
}

/** The Worker's variables, as Cloudflare's runtime hands them to its code. */
declare module 'cloudflare:workers' {
  /**
   * The part of an object that was read, as the bucket names it: a length
   * from an offset, or the last bytes.
   */
  export interface StoredRange {
    offset?: number;
    length?: number;
    suffix?: number;
  }

  /** One object of a bucket, as far as the site reads it, without its body. */
  export interface StoredObject {
    readonly size: number;
    readonly httpEtag: string;
    /** The part that was read, when a request named one. */
    readonly range?: StoredRange;
  }

  /** One object of a bucket with its body. */
  export interface StoredBody extends StoredObject {
    readonly body: ReadableStream;
    text(): Promise<string>;
  }

  export const env: {
    /** The origin the Worker reaches the service at. */
    SERVICE_ORIGIN?: string;
    /** The bucket the published datasets are in. */
    DATA?: {
      get(key: string): Promise<StoredBody | null>;
      /**
       * Reads an object, or the part a request's `Range` names. When the
       * request's conditions are not met, such as an `If-None-Match` naming
       * the object's own version, the object comes without its body.
       */
      get(
        key: string,
        options: {range?: Headers; onlyIf?: Headers},
      ): Promise<StoredBody | StoredObject | null>;
      head(key: string): Promise<StoredObject | null>;
      list(options: {prefix: string}): Promise<{objects: Array<{key: string}>}>;
    };
  };

  /** Keeps the Worker running after it has answered, until the work is done. */
  export function waitUntil(promise: Promise<unknown>): void;
}
