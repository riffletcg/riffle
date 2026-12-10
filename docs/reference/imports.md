# Imports between the platform's packages

Written by `scripts/import-graph.py` from the code's own imports; CI fails when this page is stale, so edit the code or the table, never the page. What each package may import is the table in `tests/repo/names.toml`, from the design's package table; `pyproject.toml`'s import-linter contracts, which `scripts/import-contracts.py` writes from that table, fail CI when an import breaks it (`uv run lint-imports`).

## Which package imports which

| imports | `cli` | `notes` | `analysis` | `pipeline` | `releases` | `lists` | `jobs` | `collection` | `build` | `pictures` | `captures` | `sources` | `curation` | `common` |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `cli` | · | ● | ● |  | ● | ● | ● |  | ● |  | ● | ● | ● | ● |
| `notes` |  | · |  |  |  | ● |  | ● | ● |  |  |  | ● | ● |
| `analysis` |  |  | · |  |  | ● |  | ● | ● |  |  |  |  | ● |
| `pipeline` |  |  |  | · |  |  | ● |  | ● | ● |  | ● | ● | ● |
| `releases` |  |  |  |  | · |  |  |  | ● | ● |  |  | ● | ● |
| `lists` |  |  |  |  |  | · |  |  | ● |  |  |  | ● | ● |
| `jobs` |  |  |  |  |  |  | · |  | ● |  | ● | ● |  | ● |
| `collection` |  |  |  |  |  |  |  | · | ● |  |  |  |  |  |
| `build` |  |  |  |  |  |  |  |  | · | ● | ● | ● | ● | ● |
| `pictures` |  |  |  |  |  |  |  |  |  | · |  | ● |  | ● |
| `captures` |  |  |  |  |  |  |  |  |  |  | · | ● |  | ● |
| `sources` |  |  |  |  |  |  |  |  |  |  |  | · |  | ● |
| `curation` |  |  |  |  |  |  |  |  |  |  |  |  | · | ● |
| `common` |  |  |  |  |  |  |  |  |  |  |  |  |  | · |

What it shows: which of the platform's packages import which, as the code stands. How to read it: a row's package imports each package whose column holds a ●; the packages are ordered so that each imports only packages listed after it. Why a matrix: it shows every pair at once, and an empty cell is as plain as a full one. Caveat: the earlier system's packages, which the command line and the older analyses still import, are left out until they are retired.

## The graph

```mermaid
%%{init: {"theme":"base","themeVariables":{"primaryColor":"#ffffff","primaryBorderColor":"#A855F7","primaryTextColor":"#111111","lineColor":"#A855F7","fontFamily":"Helvetica"}}}%%
graph TD
  cli --> notes
  cli --> analysis
  cli --> releases
  cli --> jobs
  notes --> lists
  notes --> collection
  analysis --> lists
  analysis --> collection
  pipeline --> jobs
  releases --> build
  lists --> build
  jobs --> build
  collection --> build
  build --> pictures
  build --> captures
  build --> curation
  pictures --> sources
  captures --> sources
  sources --> common
  curation --> common
```

What it shows: the same imports as the matrix, as a graph. How to read it: an arrow points from a package to one it imports, and only the longest arrows are drawn: where a package reaches another through a third, the direct arrow is left out, so the matrix has every pair. Why a graph: it shows at a glance that the build imports none of its consumers and that `common` is below everything.

## Libraries from outside the standard library

| Package | Imports |
|---|---|
| `cli` | rich, sqlalchemy, typer |
| `notes` | none |
| `analysis` | highspy, riffle_core |
| `pipeline` | dagster |
| `releases` | httpx, pyarrow |
| `lists` | riffle_core |
| `jobs` | opentelemetry |
| `collection` | riffle_core |
| `build` | PIL, dbt, duckdb, pyarrow, riffle_core |
| `pictures` | none |
| `captures` | cdxj_indexer, warcio |
| `sources` | httpx, pypdf |
| `curation` | none |
| `common` | opentelemetry |
