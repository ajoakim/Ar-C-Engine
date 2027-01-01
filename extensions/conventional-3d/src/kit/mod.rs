//! A building kit that emits meshes (Phase 90, ADR-0105): timber-framed houses, a church, a well,
//! a mill with its wheel, a bridge and the props of a tavern, all built in Rust from boxes, beams
//! and solids of revolution, so no modelling tool is needed.
//!
//! Every builder returns [`Parts`]: one mesh per [`Surface`] (plaster, timber, thatch, ...). The
//! application gives each surface a material and places the parts. Origin of a building is the
//! middle of its footprint at ground level, the front faces +Z, units metres. Geometry is
//! deterministic: the same specification gives the same bits.

pub mod audit;
mod builder;
mod buildings;
pub mod cloth;
mod clutter;
mod contract;
pub mod damage;
pub mod facade;
pub mod hero;
pub mod metal;
pub mod plants;
mod props;
pub mod street;
mod structures;
mod terrain;
mod town;
mod trees;

use std::collections::BTreeMap;

use engine_sdk::{Quat, Vec3};

pub use builder::MeshBuilder;
pub use buildings::{
    HouseSpec, Opening, RoofKind, bridge, church, house, mill_house, panel, waterwheel,
};
pub use clutter::{
    banner, barrel_stack, crate_stack, firewood_stack, hand_cart, hay_heap, laundry_line,
    market_stall, pennant_line, ragged_patch, sack_pile, sign_post,
};
pub use contract::{Contact, Emblem, FreeEnd, Meta, Round, RoundKind, Terminal};
pub use props::{
    Hearth, barrel, bench, bottle, bucket, crate_box, fence, hay_bale, lantern_post, sign_board,
    skittle, stall, table, tankard, tavern_interior, well,
};
pub use structures::{
    ARCH_DECK, ARCH_HALF, BALUSTRADE_H, STEP_STREET_WIDTH, balustrade, exterior_stair, jetty,
    lane_arch, pergola, reeds, rose_bed, rowboat, stair_length, stepped_street, wall_moss,
};
pub use terrain::{ribbon, tiled_terrain, worn_path};
pub use town::{
    Pattern, RoofShape, TownSpec, abbey_ruin, boulder, cafe_set, castle, clock_gate, flower_pot,
    fountain, hanging_lantern, hanging_sign, round_tower, stone_bridge, street_lamp, town_wall,
    townhouse, vine_row,
};
pub use trees::{TreeKind, TreeMeshes, tree};

/// What a part of a building is made of; the application picks a material for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Surface {
    /// Rough white plaster between the timbers.
    Plaster,
    /// Dark oak beams, frames, doors and shutters.
    Timber,
    /// Straw thatch.
    Thatch,
    /// Clay roof tiles.
    Tile,
    /// Cut stone: plinths, chimneys, wells, the church.
    Stone,
    /// Cobbles.
    Paving,
    /// Planks: floors, bridges, props.
    Plank,
    /// Wrought iron: hoops, hinges, lantern frames.
    Iron,
    /// Window panes lit from inside (emissive at dusk).
    Window,
    /// Cloth: awnings and banners.
    Cloth,
    /// Snow cover on roofs and sills (drawn only in the snow state).
    Snow,
    /// Embers and flames of a hearth (emissive).
    Fire,
    /// Glazed pottery and glass: tankards, bottles.
    Ceramic,
    /// Plaster in ochre (v1.18 town palette).
    PlasterOchre,
    /// Plaster in peach.
    PlasterPeach,
    /// Plaster in pale blue.
    PlasterBlue,
    /// Plaster in sage green.
    PlasterGreen,
    /// Plaster in cream.
    PlasterCream,
    /// Plaster in dusky rose.
    PlasterRose,
    /// Red-brown oak beams (the market square's timber).
    TimberRed,
    /// Slate shingles: spires, turrets, steep roofs.
    Slate,
    /// Dressed sandstone blocks: towers, bridge, church.
    Ashlar,
    /// Painted shutters.
    ShutterGreen,
    /// Shutters painted blue (v1.23).
    ShutterBlue,
    /// Damp and rain-stained plaster: the foot of a wall and the streaks under sills (v1.23).
    PlasterDamp,
    /// Bark of trees.
    Bark,
    /// Broadleaf foliage.
    Leaf,
    /// Conifer needles.
    Needle,
    /// Leaves of the scattered trees: the leaf texture graded dark to light so a crown has depth (v1.25).
    TreeLeaf,
    /// Needles of the scattered conifers, graded the same way (v1.25).
    TreeNeedle,
    /// Flowers in boxes and pots.
    Flower,
    /// Moss: a matt light green felt for the foot of stone walls (v1.35).
    Moss,
    /// Brass: clock faces, sign ornaments.
    Brass,
    /// Fired brick showing where the plaster has fallen (v1.24).
    Brick,
    /// Blue canvas: awnings, banners, washing (v1.24).
    CanvasBlue,
    /// Bleached linen and sacking (v1.24).
    CanvasWhite,
    /// Ochre canvas: awnings and pennants (v1.24).
    CanvasYellow,
    /// Rough stone of the castle: drawn from a weathered stone bake like the plaster walls (v1.26).
    CastleStone,
    /// Light plaster trim (string courses): plaster that is not baked into the weathered wall
    /// lookup, so a thin band does not carry a wall's streaks (v1.26).
    Trim,
    /// Dark grapes on the vines (v1.27).
    Grape,
    /// Vine leaves: a leaf texture with an alpha cut, so a card shows only the leaves (v1.28).
    VineLeaf,
    /// Alpha-cut leaf cards of the window boxes, pots and bushes (v1.44, ADR-0157): one quad each,
    /// the material draws both faces and casts no shadow (a leaf of ten centimetres).
    LeafCard,
    /// Dressed stones of a base course and the quoins (v1.44): the maps of [`Surface::Ashlar`], and
    /// no shadow (they stand a few centimetres proud of the wall).
    Course,
    /// Soot: the flue end of a chimney stack (v1.26).
    Soot,
    /// A film of standing water on the paving; drawn only in the wet state (v1.24).
    Puddle,
    /// Place-dependent weathering laid on a wall as alpha-cut cards (damp foot, rain and soot
    /// streaks, a mended patch, moss): the `texgen::street::Stain` atlas.
    Stain,
    // The village redesign (docs/village-redesign, step 0). None is in the village's `ALL` list or
    // look table yet: the owner of each (see 04-build-plan.md) adds its look when it first emits it.
    /// Clear window glass: dark and reflective, with the interior behind it (WP1 look, WP2 use).
    Glass,
    /// Dark window glass reflecting the sky: one window in four (R8).
    GlassDark,
    /// Lead cames between the panes (R6).
    Lead,
    /// Iron painted charcoal: pipes, gutters, brackets (R12); not shiny, not metal.
    PaintedIron,
    /// Daub: the exposed layer under lost plaster (R18).
    Daub,
    /// Lath under lost plaster (R18).
    Lath,
    /// Rubble fill under lost plaster (R18).
    RubbleFill,
    /// Painted sign boards with an emblem cell (R29).
    SignBoard,
    /// Ivy leaf cards with a leaf-shaped alpha (R24).
    LeafIvy,
    /// Rose leaflets (R25).
    LeafRose,
    /// Hedge and shrub leaves (R26).
    LeafHedge,
    /// The room behind a window: floor, ceiling beam, back wall, glow patch (R6).
    Interior,
    /// The dimmer warm glow of the room's walls, floor and ceiling round the back wall, so the
    /// light falls off towards the corners and the opening reads as a room, not a flat card.
    InteriorDim,
    /// Still water in a basin: a dark, slightly rough mirror, not the near-perfect mirror of glass.
    Water,
    /// A falling jet: pale, wet water with a little foam, round in section.
    Spray,
    /// One quoin or dressing stone with its own texture (R9).
    Quoin,
    /// Kerbstones at the foot of a facade (R35).
    Kerb,
    /// The paved gutter channel beside the kerb (R35).
    Gutter,
    /// The vault and floor of a loggia or arcade: the ashlar courses in the shade, darker than the
    /// piers and the walls they stand between (fixlist4 item 7).
    Vault,
}

impl Surface {
    /// The plaster surfaces of the town palette, a house takes one by a hash. The saturated paints
    /// (blue, ochre, red, orange) stand twice (v1.32) and the pale lime and the sage once, so a street
    /// is mostly colour with a few quiet walls.
    pub const PALETTE: [Self; 10] = [
        Self::Plaster,
        Self::PlasterOchre,
        Self::PlasterPeach,
        Self::PlasterBlue,
        Self::PlasterGreen,
        Self::PlasterCream,
        Self::PlasterRose,
        Self::PlasterBlue,
        Self::PlasterOchre,
        Self::PlasterRose,
    ];
}

/// One mesh builder per surface, plus what the builder declares about its own geometry for the
/// audit ([`Meta`]; empty for every builder that declares nothing).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parts(pub BTreeMap<Surface, MeshBuilder>, pub Meta);

impl Parts {
    /// Nothing yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The builder of `surface`, created on first use.
    pub fn on(&mut self, surface: Surface) -> &mut MeshBuilder {
        self.0.entry(surface).or_default()
    }

    /// Declare a free end at `at` facing `dir`, finished by `terminal` or meeting a wall (R4).
    pub fn end(&mut self, at: Vec3, dir: Vec3, terminal: Option<Terminal>) {
        self.1.ends.push(FreeEnd { at, dir, terminal });
    }

    /// Declare a point at `at` that must touch a support in direction `dir` (R5).
    pub fn hang(&mut self, at: Vec3, dir: Vec3) {
        self.1.hangs.push(Contact { at, dir });
    }

    /// Declare a wall fixing at `at` (R36).
    pub fn mount(&mut self, at: Vec3) {
        self.1.mounts.push(at);
    }

    /// Declare the box of an opening with its frame and shutters (R36).
    pub fn keepout(&mut self, lo: Vec3, hi: Vec3) {
        self.1.keepouts.push((lo, hi));
    }

    /// Declare a round part with `segments` around (R32).
    pub fn round(&mut self, kind: RoundKind, segments: u32) {
        self.1.rounds.push(Round { kind, segments });
    }

    /// Append every part of `other` rotated by `rotation` and moved by `at`.
    pub fn place(&mut self, other: &Parts, rotation: Quat, at: Vec3) {
        for (s, m) in &other.0 {
            self.on(*s).append(m, rotation, at);
        }
        let moved = |p: Vec3| rotation * p + at;
        self.1.ends.extend(other.1.ends.iter().map(|e| FreeEnd {
            at: moved(e.at),
            dir: rotation * e.dir,
            ..*e
        }));
        self.1.hangs.extend(other.1.hangs.iter().map(|c| Contact {
            at: moved(c.at),
            dir: rotation * c.dir,
        }));
        self.1.rounds.extend_from_slice(&other.1.rounds);
        self.1
            .mounts
            .extend(other.1.mounts.iter().map(|m| moved(*m)));
        self.1
            .keepouts
            .extend(other.1.keepouts.iter().map(|(lo, hi)| {
                let corners = (0..8).map(|k| {
                    moved(Vec3::new(
                        if k & 1 == 0 { lo.x } else { hi.x },
                        if k & 2 == 0 { lo.y } else { hi.y },
                        if k & 4 == 0 { lo.z } else { hi.z },
                    ))
                });
                let init = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
                corners.fold(init, |(a, b), c| (a.min(c), b.max(c)))
            }));
    }

    /// Append every part of `other` moved by `at`.
    pub fn place_at(&mut self, other: &Parts, at: Vec3) {
        self.place(other, Quat::IDENTITY, at);
    }

    /// A copy scaled by `k` about the origin (the texture coordinates scale with it, so the
    /// materials keep their size on the surface).
    #[must_use]
    pub fn scaled(&self, k: f32) -> Self {
        let mut out = self.clone();
        for (surface, m) in &mut out.0 {
            // Tiled textures keep their texel density (UVs scale with the size); an atlas cell is
            // a whole picture, and scaling its UVs would sample the neighbouring cells.
            let atlas = matches!(
                surface,
                Surface::LeafIvy | Surface::LeafRose | Surface::LeafHedge | Surface::SignBoard
            );
            for v in &mut m.vertices {
                v.position = v.position.map(|c| c * k);
                if !atlas {
                    v.uv = v.uv.map(|c| c * k);
                }
            }
        }
        for e in &mut out.1.ends {
            e.at *= k;
        }
        for c in &mut out.1.hangs {
            c.at *= k;
        }
        for m in &mut out.1.mounts {
            *m *= k;
        }
        for (lo, hi) in &mut out.1.keepouts {
            (*lo, *hi) = (*lo * k, *hi * k);
        }
        out
    }

    /// Triangles over all surfaces.
    #[must_use]
    pub fn triangles(&self) -> usize {
        self.0.values().map(MeshBuilder::triangles).sum()
    }

    /// Lowest and highest point over all surfaces.
    #[must_use]
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for m in self.0.values().filter(|m| !m.is_empty()) {
            let (a, b) = m.bounds();
            lo = lo.min(a);
            hi = hi.max(b);
        }
        (lo, hi)
    }
}

/// A small deterministic hash to pick variations from a seed.
#[must_use]
pub fn hash01(seed: u32, k: u32) -> f32 {
    let mut h = seed.wrapping_mul(0x9E37_79B1) ^ k.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every part is well formed: indices in range, unit normals, finite positions.
    fn check(name: &str, p: &Parts) {
        assert!(p.triangles() > 0, "{name} is empty");
        for (s, m) in &p.0 {
            for t in &m.indices {
                assert!(
                    (*t as usize) < m.vertices.len(),
                    "{name} {s:?}: index out of range"
                );
            }
            for v in &m.vertices {
                let n = Vec3::from(v.normal);
                assert!(Vec3::from(v.position).is_finite(), "{name} {s:?}");
                assert!(
                    (n.length() - 1.0).abs() < 1e-3,
                    "{name} {s:?}: normal {n:?}"
                );
            }
            assert_eq!(m.indices.len() % 3, 0);
        }
    }

    #[test]
    fn every_builder_makes_well_formed_geometry() {
        let spec = HouseSpec::default();
        check("house", &house(&spec));
        check("church", &church());
        check("mill", &mill_house().0);
        check("wheel", &waterwheel(2.3, 0.7, 12));
        check("bridge", &bridge(11.0, 4.4, 1.6, 2.0));
        check("barrel", &barrel(0.95, 0.38));
        check("crate", &crate_box(0.7));
        check("bale", &hay_bale(0.6, 1.1));
        check("bench", &bench(1.5, 0.45));
        check("table", &table(1.6, 0.8, 0.78));
        check("well", &well(1.2));
        check("stall", &stall(2.6, 1.8, 1));
        check("fence", &fence(8.0));
        check("lantern", &lantern_post(3.4).0);
        check("sign", &sign_board().0);
        check("tankard", &tankard());
        check("bottle", &bottle());
        check("skittle", &skittle());
        check("tavern", &tavern_interior(12.0, 9.0, 3.0).0);
        check("cart", &hand_cart(1));
        check("crates", &crate_stack(2));
        check("barrels", &barrel_stack(3));
        check("sacks", &sack_pile(4, 5));
        check("firewood", &firewood_stack(1.6, 0.9, 5));
        check("hay", &hay_heap(6));
        check("market stall", &market_stall(2.8, 1.8, 7));
        check("sign post", &sign_post(8));
        check("banner", &banner(0.7, 2.0, 9));
        let (a, b) = (Vec3::new(0.0, 3.5, 0.0), Vec3::new(5.0, 3.6, 0.5));
        check("washing", &laundry_line(a, b, 10));
        check("pennants", &pennant_line(a, b, 11));
    }

    #[test]
    fn the_same_specification_gives_the_same_bits_and_a_seed_changes_the_house() {
        let a = HouseSpec::default();
        assert_eq!(house(&a), house(&a));
        let b = HouseSpec {
            seed: 2,
            ..a.clone()
        };
        assert_ne!(house(&a), house(&b));
    }

    #[test]
    fn a_house_stays_within_its_footprint_and_roof() {
        let s = HouseSpec::default();
        let (lo, hi) = house(&s).bounds();
        let reach_x = s.width * 0.5 + 0.6;
        let reach_z = s.depth * 0.5 + s.jetty + s.overhang + 0.6;
        assert!(lo.x > -reach_x && hi.x < reach_x, "{lo:?} {hi:?}");
        assert!(lo.z > -reach_z && hi.z < reach_z, "{lo:?} {hi:?}");
        assert!(
            lo.y >= -1.01 && hi.y > s.storey * s.floors as f32,
            "{lo:?} {hi:?}"
        );
        // Windows light up: every house has lit panes, thatch or tile, timber and plaster.
        let p = house(&s);
        for surface in [
            Surface::Window,
            Surface::Timber,
            Surface::Plaster,
            Surface::Thatch,
            Surface::Stone,
        ] {
            assert!(
                p.0.get(&surface).is_some_and(|m| !m.is_empty()),
                "{surface:?}"
            );
        }
    }

    #[test]
    fn town_house_windows_are_recessed_and_old_houses_sag_a_little() {
        use super::town::{TownSpec, townhouse};
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for seed in 1..40 {
            let spec = TownSpec::from_seed(seed, 7.0, 9.0, 3);
            let (parts, _) = townhouse(&spec);
            // The glass of the front wall sits behind the wall plane, which is at depth / 2. The
            // bulge (v1.39) moves the wall itself by up to 0.2 m, so the plane is the unbulged one.
            let (straight, _) = townhouse(&TownSpec {
                bulge: 0.0,
                ..spec.clone()
            });
            let front = spec.depth * 0.5;
            let glass: Vec<f32> = [Surface::Window, Surface::Ceramic]
                .iter()
                .filter_map(|s| straight.0.get(s))
                .flat_map(|m| m.vertices.iter())
                .filter(|v| (v.position[2] - front).abs() < 0.4 && v.position[1] < spec.ground)
                .map(|v| v.position[2] - front)
                .collect();
            // A cross-wing's hanging lantern reaches the front plane; its glass is not a window.
            if !glass.is_empty() && spec.wing.is_none() {
                assert!(glass.iter().all(|z| *z < -0.1), "seed {seed}: {glass:?}");
            }
            // The ridge is lower than the nominal one by a few centimetres, never by a lot.
            let top = parts.0[&spec.roofing]
                .vertices
                .iter()
                .fold(f32::MIN, |m, v| m.max(v.position[1]));
            let d = top - spec.ridge_height();
            assert!(d > -0.1 && d < 0.5, "seed {seed}: ridge {d}");
            (lo, hi) = (lo.min(d), hi.max(d));
        }
        assert!(
            hi - lo > 0.05,
            "the ridges differ from house to house: {lo} {hi}"
        );
    }

    #[test]
    fn an_open_door_has_no_leaf_and_a_closed_one_has() {
        let closed = house(&HouseSpec::default());
        let open = house(&HouseSpec {
            open_door: true,
            ..HouseSpec::default()
        });
        let planks = |p: &Parts| p.0.get(&Surface::Plank).map_or(0, MeshBuilder::triangles);
        assert!(planks(&closed) > planks(&open));
    }

    #[test]
    fn hash01_is_in_range_and_spread() {
        let v: Vec<f32> = (0..1000).map(|k| hash01(7, k)).collect();
        assert!(v.iter().all(|x| (0.0..1.0).contains(x)));
        let mean = v.iter().sum::<f32>() / 1000.0;
        assert!((mean - 0.5).abs() < 0.05, "{mean}");
    }
}
