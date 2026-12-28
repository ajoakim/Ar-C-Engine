# Phase 207 (v1.45): the windowed hitch

Goal: find and fix the frame-rate hiccups of the real window (user report: max 236 ms, 5.9 MiB in 40 uploads every frame, 2069 draws), with root causes only.

Plan items (from the milestone request): 1 windowed trace and scripted walk; 2 persistent instance buffers (no per-frame 5.9 MiB); 3 tighten the walk test (p99 <= 1.5 budget, max <= 2); 4 occlusion culling A/B with pop-in check; 5 instanced plants, chimney relief, roof-tile poses; 6 a real windowed close-during-load test; 7 (added) texture flutter, brick walls shimmer when moving; 8 (added) the upper section of the tallest wall shimmers while approaching it (shadow cascades, depth, POM, AO, probes), bisect by toggles and add the approach to the QA flicker test.

Done in this phase: item 1 (trace and findings, see ADR-0158). Not done: items 2 to 8.
