//! Roads, sidewalks, plazas, paths and bridges — civil infrastructure.

use bevy::math::Rect;
use bevy::prelude::*;

use crate::city::materials::CityMaterials;
use crate::city::mesh_builder::MeshBuilder;
use crate::island::CityRoot;
use crate::plan::*;
use crate::util::color::hex;
use crate::util::color::palette::*;
use crate::world::terrain::add_kerb;

const Y_ASPHALT: f32 = 0.02;
const Y_COBBLE: f32 = 0.03;
const Y_DIRT: f32 = 0.02;
const Y_MARKING: f32 = 0.038;
const Y_PLAZA_STONE: f32 = 0.065;
const Y_PLAZA_CONCRETE: f32 = 0.065;
const Y_PLAZA_PARK: f32 = 0.09;
const Y_SIDEWALK_TOP: f32 = 0.14;
const Y_PATH: f32 = 0.155;

#[inline]
fn add_slab(b: &mut MeshBuilder, r: Rect, y: f32, color: Color) {
    b.add_quad(
        Vec3::new(r.min.x, y, r.max.y),
        Vec3::new(r.max.x, y, r.max.y),
        Vec3::new(r.max.x, y, r.min.y),
        Vec3::new(r.min.x, y, r.min.y),
        color,
    );
}

/// Emits 4 non-overlapping edge slabs forming `outer \ inner` at height `y` (zero Z-fighting).
fn add_frame(b: &mut MeshBuilder, outer: Rect, inner: Rect, y: f32, color: Color) {
    if inner.min.y > outer.min.y {
        add_slab(
            b,
            Rect::from_corners(outer.min, vec2(outer.max.x, inner.min.y)),
            y,
            color,
        );
    }
    if outer.max.y > inner.max.y {
        add_slab(
            b,
            Rect::from_corners(vec2(outer.min.x, inner.max.y), outer.max),
            y,
            color,
        );
    }
    if inner.min.x > outer.min.x {
        add_slab(
            b,
            Rect::from_corners(vec2(outer.min.x, inner.min.y), vec2(inner.min.x, inner.max.y)),
            y,
            color,
        );
    }
    if outer.max.x > inner.max.x {
        add_slab(
            b,
            Rect::from_corners(vec2(inner.max.x, inner.min.y), vec2(outer.max.x, inner.max.y)),
            y,
            color,
        );
    }
}

pub fn spawn_infrastructure(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mats: Res<CityMaterials>,
    plan: Res<CityPlan>,
    root: Res<CityRoot>,
) {
    let root = root.0;
    spawn_roads(&mut commands, &mut meshes, &mats, &plan, root);
    spawn_sidewalks(&mut commands, &mut meshes, &mats, &plan, root);
    spawn_plazas(&mut commands, &mut meshes, &mats, &plan, root);
    spawn_paths(&mut commands, &mut meshes, &mats, &plan, root);
    spawn_bridges(&mut commands, &mut meshes, &mats, &plan, root);
}

fn spawn_matte(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mat: &Handle<StandardMaterial>,
    name: &'static str,
    b: MeshBuilder,
    root: Entity,
) {
    if b.is_empty() {
        return;
    }
    let mesh = meshes.add(b.build());
    commands.spawn((
        Name::new(name),
        Mesh3d(mesh),
        MeshMaterial3d(mat.clone()),
        ChildOf(root),
    ));
}

/// Textured carriageway slab: world-space (city local) UVs, one asphalt tile per 5 m.
fn add_asphalt_slab(b: &mut MeshBuilder, r: Rect, y: f32) {
    let uv = |x: f32, z: f32| Vec2::new(x / 5.0, z / 5.0);
    b.add_quad_uv(
        Vec3::new(r.min.x, y, r.max.y),
        Vec3::new(r.max.x, y, r.max.y),
        Vec3::new(r.max.x, y, r.min.y),
        Vec3::new(r.min.x, y, r.min.y),
        Color::WHITE,
        [
            uv(r.min.x, r.max.y),
            uv(r.max.x, r.max.y),
            uv(r.max.x, r.min.y),
            uv(r.min.x, r.min.y),
        ],
    );
}

// ---------------------------------------------------------------------------
// Roads
// ---------------------------------------------------------------------------

fn spawn_roads(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &CityMaterials,
    plan: &CityPlan,
    root: Entity,
) {
    let mut asphalt = MeshBuilder::new();
    let mut markings = MeshBuilder::new();
    let mut cobble = MeshBuilder::new();
    let mut dirt = MeshBuilder::new();

    for road in plan.roads.iter() {
        let horiz = road.horizontal();
        let half = road.width * 0.5;
        let r = if horiz {
            Rect::from_corners(
                vec2(road.a.x.min(road.b.x), road.a.y - half),
                vec2(road.a.x.max(road.b.x), road.a.y + half),
            )
        } else {
            Rect::from_corners(
                vec2(road.a.x - half, road.a.y.min(road.b.y)),
                vec2(road.a.x + half, road.a.y.max(road.b.y)),
            )
        };
        match road.kind {
            RoadKind::Asphalt => add_asphalt_slab(&mut asphalt, r, Y_ASPHALT),
            RoadKind::Cobble => {
                // Non-overlapping borders + two-tone courses (no coplanar Z-fighting).
                let margin = 0.35;
                if horiz {
                    add_slab(
                        &mut cobble,
                        Rect::from_corners(r.min, vec2(r.max.x, r.min.y + margin)),
                        Y_COBBLE,
                        COBBLE,
                    );
                    add_slab(
                        &mut cobble,
                        Rect::from_corners(vec2(r.min.x, r.max.y - margin), r.max),
                        Y_COBBLE,
                        COBBLE,
                    );
                } else {
                    add_slab(
                        &mut cobble,
                        Rect::from_corners(r.min, vec2(r.min.x + margin, r.max.y)),
                        Y_COBBLE,
                        COBBLE,
                    );
                    add_slab(
                        &mut cobble,
                        Rect::from_corners(vec2(r.max.x - margin, r.min.y), r.max),
                        Y_COBBLE,
                        COBBLE,
                    );
                }
                let band = 1.6;
                let mut s = if horiz { r.min.x } else { r.min.y };
                let end = if horiz { r.max.x } else { r.max.y };
                let mut i = 0;
                while s < end - 0.01 {
                    let s1 = (s + band).min(end);
                    let c = if i % 2 == 0 { COBBLE } else { hex(0x978c7e) };
                    let piece = if horiz {
                        Rect::from_corners(vec2(s, r.min.y + margin), vec2(s1, r.max.y - margin))
                    } else {
                        Rect::from_corners(vec2(r.min.x + margin, s), vec2(r.max.x - margin, s1))
                    };
                    add_slab(&mut cobble, piece, Y_COBBLE, c);
                    s = s1;
                    i += 1;
                }
            }
            RoadKind::Dirt => add_slab(&mut dirt, r, Y_DIRT, DIRT),
        }
    }

    // Dashed centre lines on asphalt carriageways.
    let dash_color = hex(0xd9d3bf);
    for (i, road) in plan.roads.iter().enumerate() {
        if road.kind != RoadKind::Asphalt {
            continue;
        }
        let horiz = road.horizontal();
        let (a0, a1, perp) = if horiz {
            (road.a.x.min(road.b.x), road.a.x.max(road.b.x), road.a.y)
        } else {
            (road.a.y.min(road.b.y), road.a.y.max(road.b.y), road.a.x)
        };
        let mut s = a0 + 3.0;
        while s + 3.0 < a1 - 2.5 {
            let mid = s + 1.5;
            let (along, across) = if horiz { (mid, perp) } else { (perp, mid) };
            let _ = (along, across);
            // Skip dashes that would cross another street's carriageway.
            let blocked = plan.roads.iter().enumerate().any(|(j, o)| {
                if j == i || o.horizontal() == horiz {
                    return false;
                }
                let (oc_along, o_ext_lo, o_ext_hi, o_half) = if horiz {
                    let zlo = o.a.y.min(o.b.y);
                    let zhi = o.a.y.max(o.b.y);
                    (o.a.x, zlo, zhi, o.width * 0.5)
                } else {
                    let xlo = o.a.x.min(o.b.x);
                    let xhi = o.a.x.max(o.b.x);
                    (o.a.y, xlo, xhi, o.width * 0.5)
                };
                (mid - oc_along).abs() < o_half + 2.4 && perp > o_ext_lo && perp < o_ext_hi
            });
            // Skip dashes under the boulevard crossing (x ≈ 0, z ∈ [-57, -19]).
            let under_boulevard =
                horiz && perp < -19.0 && perp > -57.0 && (s + 3.0 > -7.2 && s < 7.2);
            if !blocked && !under_boulevard {
                let r = if horiz {
                    Rect::from_corners(vec2(s, perp - 0.08), vec2(s + 3.0, perp + 0.08))
                } else {
                    Rect::from_corners(vec2(perp - 0.08, s), vec2(perp + 0.08, s + 3.0))
                };
                add_slab(&mut markings, r, Y_MARKING, dash_color);
            }
            s += 7.0;
        }
    }

    spawn_matte(
        commands,
        meshes,
        &mats.asphalt,
        "AsphaltRoads",
        asphalt,
        root,
    );
    spawn_matte(
        commands,
        meshes,
        &mats.matte,
        "RoadMarkings",
        markings,
        root,
    );
    spawn_matte(commands, meshes, &mats.matte, "CobbleRoads", cobble, root);
    spawn_matte(commands, meshes, &mats.matte, "DirtLanes", dirt, root);
}

// ---------------------------------------------------------------------------
// Sidewalks
// ---------------------------------------------------------------------------

fn spawn_sidewalks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &CityMaterials,
    plan: &CityPlan,
    root: Entity,
) {
    let mut b = MeshBuilder::new();
    for r in &plan.sidewalks {
        add_kerb(&mut b, *r, 0.0, Y_SIDEWALK_TOP, SIDEWALK, CURB);
    }
    spawn_matte(commands, meshes, &mats.matte, "Sidewalks", b, root);
}

// ---------------------------------------------------------------------------
// Plazas
// ---------------------------------------------------------------------------

fn spawn_plazas(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &CityMaterials,
    plan: &CityPlan,
    root: Entity,
) {
    let mut stone = MeshBuilder::new();
    let mut concrete = MeshBuilder::new();
    let mut park = MeshBuilder::new();

    for plaza in &plan.plazas {
        match *plaza {
            PlazaSpec::Rect {
                rect: r,
                kind: PlazaKind::Stone,
            } => {
                // Darker stone border, warm field inside + inlay band (all non-overlapping).
                let border = 1.6;
                let inner =
                    Rect::from_corners(r.min + Vec2::splat(border), r.max - Vec2::splat(border));
                if inner.width() > 0.5 && inner.height() > 0.5 {
                    add_frame(&mut stone, r, inner, Y_PLAZA_STONE, PLAZA_STONE_ALT);
                    let b2 = 2.3;
                    let w = 0.45;
                    let band_outer =
                        Rect::from_corners(r.min + Vec2::splat(b2), r.max - Vec2::splat(b2));
                    let band_inner = Rect::from_corners(
                        band_outer.min + Vec2::splat(w),
                        band_outer.max - Vec2::splat(w),
                    );
                    if band_inner.width() > 2.0 && band_inner.height() > 2.0 {
                        let band_c = hex(0xc2ae8c);
                        add_frame(&mut stone, inner, band_outer, Y_PLAZA_STONE, PLAZA_STONE);
                        add_frame(&mut stone, band_outer, band_inner, Y_PLAZA_STONE, band_c);
                        add_slab(&mut stone, band_inner, Y_PLAZA_STONE, PLAZA_STONE);
                    } else {
                        add_slab(&mut stone, inner, Y_PLAZA_STONE, PLAZA_STONE);
                    }
                } else {
                    add_slab(&mut stone, r, Y_PLAZA_STONE, PLAZA_STONE_ALT);
                }
            }
            PlazaSpec::Rect {
                rect: r,
                kind: PlazaKind::Concrete,
            } => {
                // Modern paving: non-overlapping tiles of alternating greys.
                let tile = 8.0;
                let nx = (r.width() / tile).ceil().max(1.0) as i32;
                let nz = (r.height() / tile).ceil().max(1.0) as i32;
                for ix in 0..nx {
                    for iz in 0..nz {
                        let x0 = r.min.x + ix as f32 * tile;
                        let z0 = r.min.y + iz as f32 * tile;
                        let x1 = (x0 + tile).min(r.max.x);
                        let z1 = (z0 + tile).min(r.max.y);
                        if x1 - x0 < 0.05 || z1 - z0 < 0.05 {
                            continue;
                        }
                        let c = if (ix + iz) % 2 == 0 {
                            PLAZA_CONCRETE
                        } else {
                            PLAZA_CONCRETE_ALT
                        };
                        add_slab(
                            &mut concrete,
                            Rect::from_corners(vec2(x0, z0), vec2(x1, z1)),
                            Y_PLAZA_CONCRETE,
                            c,
                        );
                    }
                }
                // Darker perimeter band.
                let _ = &mut concrete;
            }
            PlazaSpec::Rect {
                rect: r,
                kind: PlazaKind::Park,
            } => {
                // Small paved resting area inside a park (non-overlapping border + centre).
                let inner =
                    Rect::from_corners(r.min + Vec2::splat(0.6), r.max - Vec2::splat(0.6));
                if inner.width() > 0.2 && inner.height() > 0.2 {
                    add_frame(&mut park, r, inner, Y_PLAZA_PARK, PARK_PAVING);
                    add_slab(&mut park, inner, Y_PLAZA_PARK, PATH_PAVING);
                } else {
                    add_slab(&mut park, r, Y_PLAZA_PARK, PARK_PAVING);
                }
            }
            PlazaSpec::Disc {
                center,
                radius,
                kind,
            } => {
                let y = Y_PLAZA_PARK;
                let ring_w = (radius * 0.16).clamp(1.2, 2.2);
                let inner_c = match kind {
                    PlazaKind::Park => PARK_PAVING,
                    PlazaKind::Stone => PLAZA_STONE,
                    PlazaKind::Concrete => PLAZA_CONCRETE,
                };
                let outer_c = hex(0xb7a88c);
                park.add_disc(
                    Vec3::new(center.x, y, center.y),
                    radius - ring_w,
                    40,
                    inner_c,
                    true,
                );
                park.add_ring(
                    Vec3::new(center.x, y, center.y),
                    radius - ring_w,
                    radius,
                    40,
                    outer_c,
                    true,
                );
            }
        }
    }

    spawn_matte(commands, meshes, &mats.matte, "StonePlazas", stone, root);
    spawn_matte(
        commands,
        meshes,
        &mats.matte,
        "ConcretePlazas",
        concrete,
        root,
    );
    spawn_matte(commands, meshes, &mats.matte, "ParkPaving", park, root);
}

// ---------------------------------------------------------------------------
// Paths (promenades, boulevard, park walks, garden paths, cottage walks)
// ---------------------------------------------------------------------------

fn spawn_paths(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &CityMaterials,
    plan: &CityPlan,
    root: Entity,
) {
    let mut b = MeshBuilder::new();
    for path in &plan.paths {
        let color = if path.width >= 12.0 {
            // Central boulevard: warm terracotta paving.
            hex(0xc9ab84)
        } else if path.width <= 1.6 {
            hex(0xbfae8c)
        } else {
            PARK_PAVING
        };
        b.add_ribbon(&path.points, path.width, Y_PATH, color, None);
    }
    spawn_matte(commands, meshes, &mats.matte, "Paths", b, root);
}

// ---------------------------------------------------------------------------
// Bridges
// ---------------------------------------------------------------------------

fn spawn_bridges(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &CityMaterials,
    plan: &CityPlan,
    root: Entity,
) {
    let mut b = MeshBuilder::new();
    for spec in &plan.bridges {
        add_bridge(&mut b, spec);
    }
    spawn_matte(commands, meshes, &mats.matte, "Bridges", b, root);
}

fn add_bridge(b: &mut MeshBuilder, spec: &BridgeSpec) {
    let x = spec.x;
    let w = spec.width;
    let hw = w * 0.5;
    let x0 = x - hw;
    let x1 = x + hw;
    let z0 = spec.z0;
    let z1 = spec.z1;
    let len = z1 - z0;
    let zc = (z0 + z1) * 0.5;
    let deck_top = 0.18;
    let stone = spec.kind == BridgeKind::Stone;

    let deck_col = if stone {
        BRIDGE_STONE_DARK
    } else {
        BRIDGE_CONCRETE
    };
    let pave_col = if stone { BRIDGE_STONE } else { hex(0xc6c7c3) };

    // Structural deck body (top face sits 2.5 cm below surface paving so it never Z-fights).
    b.add_box(
        Vec3::new(x, (deck_top - 0.85) * 0.5, zc),
        Vec3::new(w, deck_top + 0.85, len),
        deck_col,
    );

    let surface_y = deck_top + 0.025;
    let deck_rect = Rect::from_corners(vec2(x0, z0), vec2(x1, z1));

    // Roadway strip + sidewalks (non-overlapping) for road bridges,
    // or non-overlapping decorative median strips for pedestrian bridges.
    if spec.roadway > 0.0 {
        let rw = spec.roadway - 2.2;
        let rx0 = x - rw * 0.5;
        let rx1 = x + rw * 0.5;
        let road_rect = Rect::from_corners(vec2(rx0, z0 + 0.7), vec2(rx1, z1 - 0.7));
        add_frame(b, deck_rect, road_rect, surface_y, pave_col);
        add_slab(b, road_rect, surface_y, ASPHALT);
        // Dashed line raised cleanly above the roadway.
        let mut z = z0 + 3.0;
        while z + 2.6 < z1 - 2.5 {
            add_slab(
                b,
                Rect::from_corners(vec2(x - 0.08, z), vec2(x + 0.08, z + 2.6)),
                surface_y + 0.02,
                hex(0xd9d3bf),
            );
            z += 6.5;
        }
        // Curbs between sidewalk and roadway.
        for cx in [rx0 - 0.08, rx1 + 0.08] {
            b.add_box(
                Vec3::new(cx, surface_y + 0.055, zc),
                Vec3::new(0.12, 0.11, len - 1.2),
                CURB,
            );
        }
    } else {
        // Pedestrian bridge: non-overlapping outer paving, darker stone median, and centre inlay.
        let mid_rect = Rect::from_corners(vec2(x - 1.7, z0 + 1.4), vec2(x + 1.7, z1 - 1.4));
        let center_rect = Rect::from_corners(vec2(x - 0.35, z0 + 2.0), vec2(x + 0.35, z1 - 2.0));
        add_frame(b, deck_rect, mid_rect, surface_y, pave_col);
        add_frame(b, mid_rect, center_rect, surface_y, PLAZA_STONE_ALT);
        add_slab(b, center_rect, surface_y, hex(0x8f8477));
    }

    if stone {
        // Solid stone parapets with a projecting cap.
        let pt = 0.6;
        let par_h = 0.94; // from deck top to top of parapet body
        for (px0, px1) in [(x0, x0 + pt), (x1 - pt, x1)] {
            let pc = (px0 + px1) * 0.5;
            b.add_box(
                Vec3::new(pc, deck_top + par_h * 0.5, zc),
                Vec3::new(pt, par_h, len),
                BRIDGE_STONE,
            );
            // Cap stone.
            b.add_box(
                Vec3::new(pc, deck_top + par_h + 0.07, zc),
                Vec3::new(pt + 0.16, 0.14, len + 0.16),
                hex(0xd9d0bd),
            );
            // Pedestals with finials.
            for frac in [0.035, 0.34, 0.66, 0.965] {
                let pz = z0 + len * frac;
                b.add_box(
                    Vec3::new(pc, deck_top + 0.8, pz),
                    Vec3::new(pt + 0.34, 1.6, PT_SIZE),
                    hex(0xcfc4ae),
                );
                b.add_box(
                    Vec3::new(pc, deck_top + 1.68, pz),
                    Vec3::new(pt + 0.5, 0.16, PT_SIZE + 0.16),
                    hex(0xdcd3c0),
                );
                b.add_octahedron(
                    Vec3::new(pc, deck_top + 2.02, pz),
                    0.27,
                    0.28,
                    hex(0xe4dccb),
                );
            }
        }
        // Piers standing in the river.
        for frac in [0.3, 0.7] {
            let pz = z0 + len * frac;
            b.add_box(
                Vec3::new(x, (-3.3 - 0.45) * 0.5, pz),
                Vec3::new(w + 1.8, 3.3 - 0.45, 2.0),
                hex(0xa79b87),
            );
            // Cutwater / plinth cap.
            b.add_box(
                Vec3::new(x, 0.02, pz),
                Vec3::new(w + 2.2, 0.3, 2.4),
                hex(0xb4a892),
            );
        }
    } else {
        // Modern bridge: low concrete kerbs and a steel railing.
        let curb_h = 0.42;
        let curb_t = 0.32;
        for (px0, px1) in [(x0, x0 + curb_t), (x1 - curb_t, x1)] {
            let pc = (px0 + px1) * 0.5;
            b.add_box(
                Vec3::new(pc, deck_top + curb_h * 0.5, zc),
                Vec3::new(curb_t, curb_h, len),
                hex(0xd2d3cf),
            );
            // Rail posts.
            let mut z = z0 + 0.4;
            while z <= z1 - 0.3 {
                let tall = ((z - z0).abs() < 0.5) || ((z - z1).abs() < 0.5);
                let pw = if tall { 0.24 } else { 0.13 };
                b.add_box(
                    Vec3::new(pc, deck_top + curb_h + 0.55, z),
                    Vec3::new(pw, 1.1, pw),
                    BRIDGE_STEEL,
                );
                z += 2.9;
            }
            // Rails (top, mid, lower).
            for (ry, rh) in [
                (curb_h + 1.1, 0.11),
                (curb_h + 0.7, 0.07),
                (curb_h + 0.36, 0.06),
            ] {
                b.add_box(
                    Vec3::new(pc, deck_top + ry, zc),
                    Vec3::new(0.15, rh, len),
                    if ry > 1.0 {
                        BRIDGE_STEEL
                    } else {
                        hex(0x54606b)
                    },
                );
            }
        }
        // Single sculpted central pier.
        b.add_box(
            Vec3::new(x, (-3.3 - 0.45) * 0.5, zc),
            Vec3::new(w - 4.0, 3.3 - 0.45, 1.7),
            hex(0x9fa19d),
        );
        // Accent stripe along the deck edge.
        for px in [x0 - 0.01, x1 + 0.01] {
            b.add_box(
                Vec3::new(px, deck_top - 0.35, zc),
                Vec3::new(0.05, 0.16, len),
                hex(0x2aa7b8),
            );
        }
    }
}

const PT_SIZE: f32 = 0.95;
