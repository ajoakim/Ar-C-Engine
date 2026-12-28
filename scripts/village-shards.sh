#!/usr/bin/env bash
# The village GPU tests split across CI machines (one software device per process: ADR-0098 forbids two
# in one). A software rasteriser (WARP) spends ~85 s on a fresh render, mostly single-threaded scene
# build, buffer copies and shader compile, so the Windows job runs one shard per runner.
# Every test of the binary must be in exactly one shard, so a new test cannot slip through unrun.
# Usage: scripts/village-shards.sh count | check | run <index>
set -euo pipefail

BIN=(cargo test -p village-demo --locked --test gpu_village)

# Name fragments per shard. Tests that share pictures (the `pic` cache is per process) stay together.
SHARDS=(
  "the_gallery_shots_draw"
  "cloud_shadows_darken"
  "bump_maps_and_the_sky"
  "the_ground_cover_bends the_game_room_changes the_closeup_set the_walk_stays a_staged_setup the_loading_screen"
  "the_village_is_a_dusk snow_brightens"
  "the_tavern_is_lit the_wheel_the_sign the_picture_does_not_depend"
  "the_tour_moves_the_camera wet_cobbles_reflect"
  "light_shafts_brighten the_culled_village"
)

check() {
  "${BIN[@]}" --no-run
  mapfile -t ALL < <("${BIN[@]}" -- --list --format terse 2>/dev/null | sed -n 's/: test$//p')
  [[ ${#ALL[@]} -gt 0 ]] || { echo "no tests listed" >&2; exit 1; }
  for t in "${ALL[@]}"; do
    n=0
    for s in "${SHARDS[@]}"; do
      for f in $s; do [[ $t == *"$f"* ]] && n=$((n + 1)); done
    done
    if [[ $n -ne 1 ]]; then
      echo "test $t is in $n shards (want exactly 1): edit scripts/village-shards.sh" >&2
      exit 1
    fi
  done
  echo "all ${#ALL[@]} village tests are in exactly one of ${#SHARDS[@]} shards"
}

case "${1:-}" in
  count) echo "${#SHARDS[@]}" ;;
  check) check ;;
  run)
    # shellcheck disable=SC2086
    "${BIN[@]}" -- --nocapture --test-threads=1 ${SHARDS[$2]}
    ;;
  *) echo "usage: $0 count|check|run <index>" >&2; exit 2 ;;
esac
