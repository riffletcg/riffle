/**
 * What every made-up dataset is written with: the core's fixtures it is made
 * from, and the manifest and encodings the release step writes.
 */
import {readFileSync} from 'node:fs';
import {parquetWriteBuffer} from 'hyparquet-writer';

export const contracts = new URL('../../../core/contracts/', import.meta.url);
export const readCore = (path: string) =>
  JSON.parse(readFileSync(new URL(path, contracts), 'utf8'));

export type Fields = Record<string, unknown>;
export interface CoreRow {
  id: string;
  fields: Fields;
}

/** A dataset's files, by their path within its version. */
export type Files = Map<string, Uint8Array>;

export const day = '2026-12-02T00:00:00Z';
export const list = (value: unknown) =>
  Array.isArray(value) ? value : [value];

export const text = (value: string) => new TextEncoder().encode(value);
export const json = (value: unknown) => text(JSON.stringify(value) + '\n');

export function manifest(dataset: string, version: string) {
  return {
    manifest_version: '2.0.0',
    dataset,
    version,
    channel: 'latest',
    created: day,
    license: {
      spdx: 'CC-BY-4.0',
      url: 'https://creativecommons.org/licenses/by/4.0/',
      covers: 'Written for the tests.',
    },
    attributions: [
      {
        source: 'riffle',
        text: 'Written for the tests.',
        columns: [],
        used_under: 'test',
      },
    ],
  };
}

const string = {type: 'BYTE_ARRAY', converted_type: 'UTF8'} as const;
const listOf = (name: string) => [
  {name, repetition_type: 'OPTIONAL', converted_type: 'LIST', num_children: 1},
  {name: 'list', repetition_type: 'REPEATED', num_children: 1},
  {name: 'element', ...string, repetition_type: 'OPTIONAL'},
];
const mapOf = (name: string) => [
  {name, repetition_type: 'OPTIONAL', converted_type: 'MAP', num_children: 1},
  {name: 'key_value', repetition_type: 'REPEATED', num_children: 2},
  {name: 'key', ...string, repetition_type: 'REQUIRED'},
  {name: 'value', ...string, repetition_type: 'OPTIONAL'},
];

export type Column = {
  name: string;
  kind: 'string' | 'double' | 'int' | 'bool' | 'date' | 'list' | 'map';
};

/** Writes rows as a Parquet table, with list and map columns as Arrow writes them. */
export function parquet(columns: Column[], rows: Fields[]): Uint8Array {
  const schema: Record<string, unknown>[] = [
    {name: 'root', num_children: columns.length},
  ];
  for (const {name, kind} of columns) {
    const optional = {name, repetition_type: 'OPTIONAL'};
    if (kind === 'list') schema.push(...listOf(name));
    else if (kind === 'map') schema.push(...mapOf(name));
    else if (kind === 'string') schema.push({...optional, ...string});
    else if (kind === 'double') schema.push({...optional, type: 'DOUBLE'});
    else if (kind === 'int') schema.push({...optional, type: 'INT32'});
    else if (kind === 'bool') schema.push({...optional, type: 'BOOLEAN'});
    else schema.push({...optional, type: 'INT32', converted_type: 'DATE'});
  }
  const columnData = columns.map(({name, kind}) => ({
    name,
    data: rows.map(row => {
      const value = row[name] ?? null;
      return kind === 'date' && value !== null
        ? new Date(`${value}T00:00:00Z`)
        : value;
    }),
  }));
  // The writer's types say every schema element; the plain records above are those elements.
  return new Uint8Array(
    parquetWriteBuffer({schema: schema as never, columnData}),
  );
}

/** Lists a release's Parquet tables in its manifest, as the release step does. */
export const listed = (tables: Array<[string, Uint8Array]>) =>
  tables.map(([table, body]) => ({
    table,
    path: `${table}.parquet`,
    bytes: body.length,
  }));
