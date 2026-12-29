# 01 Design brief: the new village

All numbers are metres. Eye height is 1.65 m (walk) and 1.7 m (stills). A player at 3.5 m/s covers
a 6 m street in under two seconds, so every 6 m of frontage must hold something worth looking at
and every 1 m stop must survive a 0.5 m close-up (ADR-0157).

## 1. Principles

1. Design for the band 0 to 4 m above the street. That is 70 percent of every walking frame. Roofs
   and upper storeys read as silhouette and colour; the ground band is where detail is read.
2. A street is a sequence of reveals, not a corridor: bends, a narrowing, an arch, a step, a view
   that opens. Every straight run is at most 40 m and ends in a terminus (a fountain, a tower, a
   gate, a gable on the axis).
3. Real proportions first, then stylisation. Stylisation is colour, slight crookedness (the existing
   `warp`, keep it) and exaggerated roof pitch, not wrong scale.
4. Variety by composition of few well-made parts (8 hero types x palette x 5 optional features),
   not by many mediocre ones.
5. No lamp, pot or crate on the walking line. Dressing hugs walls, corners and doorsteps.

## 2. Plan (origin = middle of the market square, +Z south toward the river, +X east)

```
                     N   (hill, castle 150 m NW, seen from the bridge and from Church Terrace)
        castle path ~~~~~~~~~
   Step Street (3 m)   |   Gate Tower (Torturm) + town wall
          \            |  Main Street north arm (5.5 m, 40 m, bends 12 deg at x=-6)
   Bakers' Lane  ---- Town Hall (Rathaus, arcade) ---- Church + terrace (east, +6 m up 9 steps)
   (3.4 m, 55 m,        |    MARKET SQUARE 32 x 22, fountain centre (r 2.4 basin)
    overarch at 20 m)   |    stalls W side, inn on S-W corner with benches
          \            |
           Main Street south arm (6 m, 50 m, slight S-bend) ---> Water Gate
                        |
                  STONE BRIDGE (3 arches, 5.2 m deck, 34 m) over the river (z = +95)
              mill + weir + timber jetty west (-30, +56 kept), reeds, rowing boat
```

- Ground: plateau 3.0 m over water (kept from `world.rs`). River 14 m wide at the bridge.
- Square: 32 x 22 m, not a rectangle: the south-east corner is cut by the church terrace wall, the
  north-west corner opens into Step Street. Paving falls 0.3 m toward the fountain's gully.
- Main Street: 6.0 m wide in the south arm, 5.5 m north (kerb to kerb including 0.35 m each-side
  gutter channel, cobble sett 0.10 to 0.14 m). Houses front the street directly (no grass strip;
  the current green felt strips are removed, plinth meets cobble with a 0.15 m stone kerb).
- Bakers' Lane: 3.4 m, 55 m, overarch (a bridge room joining two upper floors, `lane_arch` reused)
  at 20 m; a step street section (rise 1.5 m, treads 0.30 x 0.16) at 38 m.
- Step Street: 3 m, 24 m, 12 percent grade, rises 3 m toward the castle path; ends at a small gate.
- Church Terrace: raised 1.4 m, retaining wall 1.4 m of coursed rubble with a stone parapet 0.9 m;
  nine steps 0.16 x 0.32, 3 m wide, iron handrail on the steps.
- Castle: stays at (-110, -130) on the hill (it is content that already reads in the frames: tour_00
  skyline, tour_24). Visible from (a) the bridge's crown looking north-west over roofs, (b) the end of
  Step Street, (c) the gap between the Rathaus and the Gate Tower. Never from the middle of the
  square (that view belongs to the church spire).
- Wall: crenellated stretch only on the north (Gate Tower to the castle path); river side is a
  1.6 m quay wall with mooring rings, a water gate with a portcullis slot, and a boat stair.

### Sight-line terminals (the tour's reasons to turn a corner)

| From | Looking | Terminus |
|---|---|---|
| Bridge crown, 1.7 m above deck | N up Main Street | Rathaus gable with clock, 90 m away, framed by the Water Gate arch |
| Water Gate | N | Main Street S-bend hides the square; chimneys and church spire above |
| Bend at x=-6 (Main Street) | NE | Fountain and the Rathaus arcade open up |
| Square, SE | W | Step Street mouth, castle on skyline above the roofs |
| Square, centre | E | Church terrace steps with the tower |
| Bakers' Lane entrance | W | The lane arch, a lit window in its inner face, light spilling on cobbles |
| Step Street top | S | Whole roofscape and the river as one picture |

## 3. Frontage budget and the building mix

Lot widths on the street are 5.5 to 9.5 m (a narrow burgher lot is about 6 m). A street side of 100 m
holds about 14 lots: 5 type A, 3 B, 4 C, 1 D (inn), 1 gap (alley or yard wall).

## 4. The eight hero types

Common rules: storey heights ground 2.9 (3.2 with shop), upper 2.5, then 2.3; sill 0.9 above the
floor; door leaf 0.95 to 1.1 x 2.0 to 2.15 (R3); roof tile pitch 50 to 58 degrees (tan 1.2 to 1.6),
slate 45 to 52, thatch 50; eave overhang 0.5; a stone plinth 0.5 to 0.9 m high on every building.

### A. Burgher timber-frame house (the town's bread: 40 percent)
- Footprint 6.5 x 9 m, 3 storeys + attic, gable to the street (A1) or eave to the street (A2).
- Ground storey: stone or plastered, 0.6 m plinth, one door (1.0 x 2.1, round or segment arch in
  stone surround 1.3 x 2.35 outer), 1 to 2 windows 0.7 x 1.0 grouped in a stone frame.
- Jetty 0.40 at the first floor, 0.35 at the second (one bressumer per floor 0.22 x 0.28 with
  joist ends 0.1 x 0.14 at 0.5 m centres visible under it, and a carved or chamfered knee brace
  every 1.2 m).
- Upper storeys: frame posts 0.16, rails 0.14, studs 0.10 at 0.55 m, infill plaster set 4 cm behind
  the timber face; braces (St Andrew cross, K brace or ogee, one pattern per house). Windows are
  casement pairs 0.55 wide x 1.05 high, grouped 2 or 3 in a *Fensterband*, 0.15 reveal, sill board.
- Roof 55 degrees, tile, 1 or 2 dormers 0.9 wide with their own tiny gable roof, chimney 0.7 x 0.9.
- Reads at 1.7 m: jetty joists and brackets at head height, a door with a worn stone step, a
  window with real bars and a flower box *below* a sill, a downpipe with bracket every 1.2 m,
  one hanging bracket sign or a lantern.

### B. Stone-ground merchant house (square and Main Street north)
- 8 x 10 m, 3 storeys, rendered upper floors (painted plaster, flat, with a plaster band course),
  ground storey of coursed ashlar 0.28 high courses.
- Stepped or scrolled gable (Renaissance) with stone coping and small finials; oriel (Erker) 2.2 wide
  x 2.4 high on corbels at the first floor, 3 canted lights with their own small roof.
- Stone window frames: jamb 0.14 wide, mullion-and-transom cross, 0.8 x 1.3 total opening with
  leaded quarries; sill 0.08 proud with drip. Wide arched carriage door 2.2 x 2.9 only on this type
  (one per street at most), with iron-strapped leaves.
- Reads: ashlar course lines with per-stone colour at head height, a stone door surround with
  chamfers and a date stone, iron window grilles on the ground floor (bars 12 mm at 0.12 pitch).

### C. Terrace cottage (side streets, 35 percent)
- 5.5 to 6.5 m wide x 7 deep, 2 storeys, eaves to the street, no jetty or 0.25 jetty only.
- Door 0.95 x 2.0 with a step 0.18 and a boot scraper; one or two 0.6 x 0.9 windows with shutters
  that are *folded open* against the wall (hinge pintles, shutter dogs) or closed with a heart cut.
- Roof 50 degrees, tiles with ridge tiles; shared chimney stack between neighbours.
- Plaster in a limewash colour with a visible 8 to 10 cm plaster-loss patch showing lath and rubble,
  hard-edged (R12), and a 0.4 m high tarred or stone plinth.
- Reads: the small door, the worn step, the lantern bracket and a bench against the wall.

### D. Inn (Gasthaus, south-west corner of the square)
- 9 x 11 m, corner building, 3 storeys, jetty on two sides, carriage arch 2.4 x 2.8 to the yard
  (the lit courtyard seen through it).
- Hanging bracket sign (wrought iron scroll, painted emblem board 0.55 x 0.7, two chains) at 2.6 m,
  *ale bush* pole or garland, outdoor trestle tables, benches, a barrel table and a cellar hatch
  (iron-bound double flaps 0.9 x 1.4, angled 20 degrees) in the pavement.
- Lit windows: more of them, with visible interior (R6), people-height silhouettes are not required.
- Reads: sign, hatch, benches, steam from a chimney, the loudest warm light in the square.

### E. Town Hall (Rathaus, north side of the square)
- 16 x 11 m, 2 storeys over an open arcade of 4 round arches (span 3.2, pier 0.9 square, height 3.6),
  arcade floor 0.3 m above the square, vaulted ceiling visible, bench stones between piers.
- External stair with stone balustrade to the first-floor door (1.2 x 2.3), a small bell turret
  (octagonal, 32 segments cone) and a clock face (brass numerals, relief), painted coat of arms.
- Roof 50 degrees tile, 3 dormers; wall in red or ochre render with stone quoins 0.35 x 0.25 (R9).
- Reads: arcade shadow vs lit square, clock face, the notice board and a pillory block.

### F. Church and terrace (east of the square)
- Nave 9 x 22 m, wall 0.9 thick, buttresses every 4.5 m with stepped weathering, lancet windows
  0.5 x 2.0 with iron ferramenta and cut tracery, west tower 5.5 x 5.5, 28 m with a pointed spire
  (octagonal, 8 sides, slate), clock below the louvres; churchyard wall with lychgate.
- Stone: ashlar, per-stone colour, base course dark with damp, moss at the base (geometry-free).
- Reads: ground-level buttress rhythm, arched door with a deep splayed reveal (0.6) and iron strapwork.

### G. Gate Tower (Torturm) and wall
- 7 x 6 m tower, 14 m, passage 3.4 wide x 3.8 high (pointed arch), portcullis slot, murder hole,
  gate leaves 3.2 x 3.6 studded and strapped, hipped roof, hoarding on corbels.
- Wall 1.0 thick, 6 m high, wall walk with merlons 0.6 x 0.7, arrow slits 0.1 x 0.9.
- Reads: dark passage with a view beyond, strapwork on the leaves, the stone's coursing and a
  worn threshold.

### H. Mill and river houses (south-west)
- Mill 8 x 9 m stone ground floor, timber upper, wheel 3.6 m diameter (iron hub, spokes, 20 paddles),
  sluice, weir; boathouse with jetty (planks 0.18 wide, gaps 8 mm, UV in metres), reeds, a boat.
- Reads: wet stone, water motion, plank grain *along* the plank (R16), iron hub and strapping.

## 5. Per-lot recipe so a street never repeats

Pick type by lot width; palette from the 8 limewash colours with a rule: neighbours never share
a hue family; at most 2 saturated facades per 6 lots. Roof: tile red (60), tile dark (15), slate (15),
thatch (10, cottages on the edge only). One structural variation (jetty depth, oriel, bay, corner
turret) and one dressing variation (sign, planter, bench, bay window box, ladder) per lot.
Seeds drive all of it; the same seed gives the same bits (existing kit rule).

## 6. Scale sanity table (the numbers a reviewer measures in a frame)

| Object | Dimension |
|---|---|
| Door leaf | 0.95 to 1.15 wide, 1.95 to 2.15 high (carriage 2.4 x 2.8 on B/D only) |
| Casement window opening | 0.55 to 0.75 x 0.9 to 1.2; stone-framed 0.8 to 0.9 x 1.2 to 1.4 |
| Window pane (quarry) | 0.10 to 0.18 square; timber-bar pane 0.20 to 0.28 |
| Downpipe | round dia 0.09 to 0.11; gutter half-round 0.12 |
| Street lamp (post type) | 3.2 to 3.6 m, only against walls and at the square edge |
| Wall bracket lantern | 2.4 to 2.8 m above the street |
| Cobble sett | 0.10 to 0.14 x 0.10 to 0.20 |
| Quoin stone | 0.30 to 0.45 x 0.22 to 0.30, alternating long and short, 3 cm proud |
| Barrel | 0.55 dia x 0.85, 24 segments |
| Ivy leaf | 6 to 9 cm |
