# Quick: fetch must not treat partial downloads as complete

Download to `.part` with resume and retries, rename only after a size check (exact via HEAD, else
catalogue `min_bytes`), resume instead of hashing an undersized final file, restart cleanly when
Range is ignored. Unit-test the decision function; no network in tests.
