# Phase 137: vegetation colour (context)

Goal: the meadow and the distant fir forest read green, not yellow-green and dark grey (refs 4, 6, 8 are a saturated green with sunlit crowns).

Root cause found by changing one thing at a time: the procedural needle albedo was 0.04 to 0.13 per channel, far darker than a sunlit fir, so haze and tint could not help; weakening the aerial perspective (6 to 4) changed nothing visible. The meadow tint kept too much red and blue.

Decision: brighten the needle texture at the same hue, a more saturated meadow tint and tones, slightly more saturated tree tints. ADR-0139.
