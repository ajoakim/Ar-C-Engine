# Plan 195-01 summary

- Gates: see 195-VERIFICATION.md.
- Planets: no planetary crate depends on `conventional-3d` (`cargo tree -i conventional-3d`: only `village-demo`); the lit shader and `engine-render` were not changed (`engine-sdk` gained a re-export). `replay_dump` of `flight.path` run before and after, see 195-VERIFICATION.md.
- Village: no shader or village code changed; the texgen `Field` change writes 0 to the metal channel as before (village GPU tests and shards pass). No village bench was run: nothing in its render path changed.
