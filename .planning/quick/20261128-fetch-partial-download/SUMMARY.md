# Summary: planetary-bake fetch resumes partial downloads

Bug: an interrupted `fetch --download` (curl error 18) left a partial file under the final name;
the next run saw it, skipped the transfer and printed its sha256 as if complete.

Changed (`planetary-bake`: `fetch.rs`, `catalog.rs`, `main.rs`, `tests/bake.rs`):
- Transfers go to `<name>.part` (`curl -C -`, `--retry 10 --retry-all-errors --retry-delay 5`) and
  are renamed to the final name only after curl succeeds and the size check passes.
- Size check: exact size from a HEAD request (Content-Length after redirects) when available, else
  the catalogue `min_bytes` lower bound (GEBCO 2026 ice-surface zip: 3.5e9 until the exact size is
  recorded). `FetchRequest::exact_size` overrides the HEAD query (used by tests, no network).
- Existing final file: pure `decide(existing, exact, min)` -> Skip (hash it), Resume (renamed to
  `.part`, continued; the larger of final/.part is kept), Download, or Error (larger than the
  server size). A file failing the size check is never hashed or reported as present.
- Server ignoring Range (curl exit 33): partial removed, restarted from zero with a message.
- Dry-run output unchanged and starts nothing. Tests never touch the network.
