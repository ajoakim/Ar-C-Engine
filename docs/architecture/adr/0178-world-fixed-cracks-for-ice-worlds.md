# ADR-0178: world-fixed surface cracks; ice near-surface tone and linea colour

Status: accepted

Symptoms: the near-surface view of a generated ice world was a flat pale grey plain with no detail, and
the ridge lines read tan-brown from orbit.

Decisions:
- The palette draw still has no world-fixed vertex attribute (ADR-0176/0177). It does not need one: the
  fragment already has the camera-relative position, so a per-frame camera position modulo the noise
  period (2^17 m) gives a world-fixed coordinate. This is the generic `SurfaceCracks` setting (anchor,
  strength, near tint, groove colour, lip gain) on `SceneState`, forwarded to the frame uniform. No vertex layout, draw command or
  mesh change. It applies to every non-PBR lit textured draw of the scene, and it is off by default.
- The pattern (`cracked` in `lit_textured.wgsl`) is six crossing families of double ridges: planes of an
  integer wave vector bent by periodic noise. Each family fades out under a few pixels, so the orbit and
  limb views do not change. It changes shading only (albedo and normal): no height, collision, silhouette
  or LOD change, and no cast shadows. No CPU twin or parity row: the parity table covers compute kernels,
  and this is fragment shading whose result nothing reads back (the option in ADR-0177 that expected a twin
  was a vertex colour term).
- Only the textured lit path (`main_lit`) has it. The per-vertex colour layout (`fs_color`, dataset
  planets) and PBR materials ignore the setting.
- Only ice worlds set it (`planetary-app`). They also get up to 0.7 EV more exposure below 100 km.
- The ice palette's warm end moved from tan to red-brown.

Not done: rocky boulders could use the same anchor for albedo grain, not for geometry.
