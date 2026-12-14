# Phase 80 verification

- TIN-01: `engine-platform` input tests.
- TIN-02: `engine-sdk` console unit tests and `tests/vars.rs::typed_console_line_sets_a_var_through_runtime_input`.
- TIN-03: `docs/sdk-usage.md` runtime variables section, ADR-0097.
- Limits: no IME preview, no cursor movement or history; the real winit event path is not run in CI.
