# Plan 177-01 summary

Benchmarks before and after run (3000 frames each, B580, 1080p; `docs/benchmarks/`); replay_dump of `flight.path` 1051 of 1051 frames byte-identical; fmt, clippy -D warnings, check-deps, shard check pass; full workspace test: see VERIFICATION. The first full test run hit a full disk (linker errors 1201, 1318): `target/debug` was deleted and rebuilt with debug info off.
