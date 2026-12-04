# ADR 0002: SQLite as the initial local store

Status: Accepted as design direction by owner on 2026-12-02. Original proposal date: 2026-12-02. Implementation and validation are tracked separately.

Context: sessions/settings/evidence need transactions, indexed reads, migrations and crash behavior with no server. High-frequency telemetry must be batched and bounded.

Decision proposal: SQLite through rusqlite, one writer, local WAL and bounded readers; version migrations, retention and quota. Runtime lives under OS user-local data outside OneDrive. Exact SQLite/crate revisions and security review are adoption gates. [Storage specification](../STORAGE.md).

Alternatives: DuckDB suits bulk analytical queries but is not necessary for the initial session writer; plain JSON/CSV lacks transactional query/migration behavior; PostgreSQL introduces deployment/operations for an offline MVP. Export remains JSON/CSV regardless of internal DB.

Consequences: measure writes/index/WAL growth and checkpoint stalls; default FULL durability until measured tradeoffs justify changes. Never copy just a live DB's main file as backup; never imply SQLite adds encryption. [SQLite WAL behavior](https://sqlite.org/wal.html), [DuckDB goals](https://duckdb.org/why_duckdb).
