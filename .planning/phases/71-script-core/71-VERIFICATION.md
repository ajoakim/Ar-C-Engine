# Phase 71 verification

- SCR-01: `there_is_no_ambient_io_clock_eval_import_or_libm`.
- SCR-02: `an_infinite_loop_is_stopped_by_the_budget_with_the_line`, `size_and_depth_limits_are_typed_errors` (host rollback checked).
- SCR-03: `errors_name_the_file_and_the_line`, `the_same_script_gives_the_same_hash_on_repeat_and_on_every_platform` (golden `0x9245793b8e0c7d05`), `the_operation_budget_counts_work_not_time`.
- SCR-04: `hot_reload_swaps_on_success_keeps_the_old_script_on_failure_and_keeps_state`.
- SCR-05: `tests/deps_only.rs`; `cargo deny check` ok; `Cargo.lock` committed.
