# Summary 206-01

What changed: the walk test skips in a dev build (a dev build costs about 50 ms a frame, so its times mean nothing) and bounds the worst frame at 100 ms; milestone documents.

What I saw and measured: the walk in release: p99 23 ms CPU, GPU max 11 ms, but isolated CPU spikes of 40 to 56 ms at about 0.5 s and 3.3 s into the walk (unexplained). Planets 3150 of 3150 identical.
