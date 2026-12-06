/** A WebAssembly module the build hands the Worker compiled. */
declare module '*.wasm?module' {
  const module: WebAssembly.Module;
  export default module;
}

/** The Worker's variables, as Cloudflare's runtime hands them to its code. */
declare module 'cloudflare:workers' {
  /** One object of a bucket, as far as the site reads it. */
  export interface StoredObject {
    readonly body: ReadableStream;
    readonly httpEtag: string;
    text(): Promise<string>;
  }

  export const env: {
    /** The origin the Worker reaches the service at. */
    SERVICE_ORIGIN?: string;
    /** The bucket the published datasets are in. */
    DATA?: {
      get(key: string): Promise<StoredObject | null>;
      list(options: {prefix: string}): Promise<{objects: Array<{key: string}>}>;
    };
  };
}
