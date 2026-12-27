# Phase 190: start-up and the first frame

v1.40 left a 21 s start-up (materials and textures 8.2 s, town geometry and upload 12.5 s) and a first presented frame of 155 to 190 ms (the render pipelines are built on first use). Goal: profile the 21 s first, then remove its causes without lowering anything the village draws, and build the pipelines before the window shows.
