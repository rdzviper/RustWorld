//! 2D-коллизии курьера и пружинный клиппинг камеры от 3-го лица.
//!
//! Изолированный модуль форка (`MANIFEST.md`). Когда в `Folombas/RustWorld#3`
//! появится общая система коллизий, этот файл можно будет удалить.

use bevy::math::Rect;
use bevy::prelude::*;

use crate::island::water::WaterSim;
use crate::island::{CITY_SCALE, CITY_X, CITY_Z};
use crate::plan::{CityPlan, JunkKind, TreeKind};

use super::shop::SHOP_CENTER;

pub const PLAYER_RADIUS: f32 = 0.42;
const DEEP_WATER_DEPTH: f32 = 0.35;
const BRIDGE_DECK_WORLD_Y: f32 = 0.205 * CITY_SCALE;

#[derive(Resource, Default, Debug)]
pub struct WorldColliders {
    /// Прямоугольные препятствия в мировых координатах (здания, Пятёрочка, парапеты мостов).
    pub rects: Vec<Rect>,
    /// Высокие стены для клиппинга камеры (только здания и Пятёрочка).
    pub cam_rects: Vec<Rect>,
    /// Круглые препятствия (фонтаны, пруды, ротонды, статуи, стволы деревьев, гаражи).
    pub circles: Vec<(Vec2, f32)>,
    /// Отрезки-препятствия с полутолщиной (заборы, живые изгороди).
    pub segments: Vec<(Vec2, Vec2, f32)>,
    /// Зоны мостов (где можно идти над водой и подниматься на полотно моста).
    pub bridges: Vec<Rect>,
}

fn to_world_pos(p: Vec2) -> Vec2 {
    Vec2::new(CITY_X + p.x * CITY_SCALE, CITY_Z + p.y * CITY_SCALE)
}

fn to_world_rect(r: Rect) -> Rect {
    Rect::from_corners(to_world_pos(r.min), to_world_pos(r.max))
}

pub fn build_colliders(plan: Res<CityPlan>, mut col: ResMut<WorldColliders>) {
    col.rects.clear();
    col.cam_rects.clear();
    col.circles.clear();
    col.segments.clear();
    col.bridges.clear();

    // 1. Здания города.
    for b in &plan.buildings {
        let wr = to_world_rect(b.footprint());
        col.rects.push(wr);
        col.cam_rects.push(wr);
    }

    // 2. Магазин «Пятёрочка» (мировые координаты: 10.2 x 12.4 м).
    let shop_rect = Rect::from_center_half_size(SHOP_CENTER, Vec2::new(5.1, 6.2));
    col.rects.push(shop_rect);
    col.cam_rects.push(shop_rect);

    // 3. Мосты: проходимая зона над водой + боковые парапеты, чтобы не упасть с моста.
    for br in &plan.bridges {
        let r = br.rect();
        // Чуть расширяем по Z на въездах/выездах, чтобы на стыке с набережной вода не блокировала шаг.
        let walk_rect = to_world_rect(Rect::from_corners(
            Vec2::new(r.min.x + 0.5, r.min.y - 1.5),
            Vec2::new(r.max.x - 0.5, r.max.y + 1.5),
        ));
        col.bridges.push(walk_rect);

        let parapet_w = 0.65;
        col.rects.push(to_world_rect(Rect::from_corners(
            Vec2::new(r.min.x, r.min.y),
            Vec2::new(r.min.x + parapet_w, r.max.y),
        )));
        col.rects.push(to_world_rect(Rect::from_corners(
            Vec2::new(r.max.x - parapet_w, r.min.y),
            Vec2::new(r.max.x, r.max.y),
        )));
    }

    // 4. Круглые препятствия.
    for f in &plan.fountains {
        col.circles
            .push((to_world_pos(f.pos), (f.radius + 0.15) * CITY_SCALE));
    }
    for p in &plan.ponds {
        col.circles
            .push((to_world_pos(p.pos), (p.radius + 0.55) * CITY_SCALE));
    }
    for r in &plan.rotundas {
        col.circles
            .push((to_world_pos(r.pos), (r.radius + 0.25) * CITY_SCALE));
    }
    for s in &plan.statues {
        col.circles.push((to_world_pos(s.pos), 1.15 * CITY_SCALE));
    }
    for t in &plan.trees {
        // Кусты проходимы, у деревьев блокируем только ствол.
        if t.kind != TreeKind::Bush {
            col.circles.push((to_world_pos(t.pos), 0.35 * CITY_SCALE));
        }
    }
    for j in &plan.junk {
        match j.kind {
            JunkKind::Garage => col.circles.push((to_world_pos(j.pos), 2.1 * CITY_SCALE)),
            JunkKind::Dumpster => col.circles.push((to_world_pos(j.pos), 0.9 * CITY_SCALE)),
            JunkKind::Dump => {}
        }
    }

    // 5. Заборы и живые изгороди.
    for f in &plan.fences {
        col.segments
            .push((to_world_pos(f.a), to_world_pos(f.b), 0.25 * CITY_SCALE));
    }
    for h in &plan.hedges {
        col.segments.push((
            to_world_pos(h.a),
            to_world_pos(h.b),
            h.width * 0.5 * CITY_SCALE,
        ));
    }

    info!(
        "folomkin: colliders ready ({} rects, {} circles, {} segments, {} bridges)",
        col.rects.len(),
        col.circles.len(),
        col.segments.len(),
        col.bridges.len()
    );
}

fn push_circle_out_of_rect(pos: Vec2, radius: f32, r: Rect) -> Vec2 {
    let closest = pos.clamp(r.min, r.max);
    let delta = pos - closest;
    let dist_sq = delta.length_squared();
    if dist_sq >= radius * radius {
        return pos;
    }
    if dist_sq > 1e-8 {
        let dist = dist_sq.sqrt();
        return closest + (delta / dist) * radius;
    }
    // Центр круга оказался внутри прямоугольника — выталкиваем к ближайшей грани.
    let d_left = (pos.x - r.min.x).abs();
    let d_right = (r.max.x - pos.x).abs();
    let d_top = (pos.y - r.min.y).abs();
    let d_bot = (r.max.y - pos.y).abs();
    let m = d_left.min(d_right).min(d_top).min(d_bot);
    if m == d_left {
        Vec2::new(r.min.x - radius, pos.y)
    } else if m == d_right {
        Vec2::new(r.max.x + radius, pos.y)
    } else if m == d_top {
        Vec2::new(pos.x, r.min.y - radius)
    } else {
        Vec2::new(pos.x, r.max.y + radius)
    }
}

fn push_circle_out_of_circle(pos: Vec2, radius: f32, center: Vec2, cr: f32) -> Vec2 {
    let min_d = radius + cr;
    let delta = pos - center;
    let dist_sq = delta.length_squared();
    if dist_sq >= min_d * min_d {
        return pos;
    }
    if dist_sq > 1e-8 {
        let dist = dist_sq.sqrt();
        center + (delta / dist) * min_d
    } else {
        center + Vec2::new(min_d, 0.0)
    }
}

fn push_circle_out_of_segment(pos: Vec2, radius: f32, a: Vec2, b: Vec2, half_w: f32) -> Vec2 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    let closest = if len_sq < 1e-8 {
        a
    } else {
        let t = ((pos - a).dot(ab) / len_sq).clamp(0.0, 1.0);
        a + ab * t
    };
    push_circle_out_of_circle(pos, radius, closest, half_w)
}

impl WorldColliders {
    pub fn on_bridge(&self, pos: Vec2) -> bool {
        self.bridges.iter().any(|r| r.contains(pos))
    }

    fn is_deep_water(&self, pos: Vec2, water: Option<&WaterSim>) -> bool {
        if self.on_bridge(pos) {
            return false;
        }
        water.is_some_and(|w| w.depth_at(pos) > DEEP_WATER_DEPTH)
    }

    fn push_out_solids(&self, mut pos: Vec2) -> Vec2 {
        // Два прохода корректно разрешают углы между двумя стенами/заборами.
        for _ in 0..2 {
            for &r in &self.rects {
                pos = push_circle_out_of_rect(pos, PLAYER_RADIUS, r);
            }
            for &(c, cr) in &self.circles {
                pos = push_circle_out_of_circle(pos, PLAYER_RADIUS, c, cr);
            }
            for &(a, b, hw) in &self.segments {
                pos = push_circle_out_of_segment(pos, PLAYER_RADIUS, a, b, hw);
            }
        }
        pos
    }

    /// Разрешает перемещение курьера `prev → desired` с учётом стен, пропсов, воды и мостов.
    /// Возвращает `(итоговый_xz, высота_y)`.
    pub fn resolve_player(&self, prev: Vec2, desired: Vec2, water: Option<&WaterSim>) -> (Vec2, f32) {
        let mut pos = self.push_out_solids(desired);

        if self.is_deep_water(pos, water) {
            // Пробуем скользить вдоль берега по осям X и Z, прежде чем откатить к prev.
            let try_x = self.push_out_solids(Vec2::new(pos.x, prev.y));
            let try_z = self.push_out_solids(Vec2::new(prev.x, pos.y));
            if !self.is_deep_water(try_x, water) {
                pos = try_x;
            } else if !self.is_deep_water(try_z, water) {
                pos = try_z;
            } else {
                pos = prev;
            }
        }

        let y = if self.on_bridge(pos) {
            BRIDGE_DECK_WORLD_Y
        } else {
            0.0
        };
        (pos, y)
    }

    /// Возвращает долю `[0.22, 1.0]` луча `pivot → eye` до ближайшей стены здания,
    /// чтобы камера от 3-го лица не проваливалась внутрь домов.
    pub fn clip_camera_ray(&self, pivot: Vec2, eye: Vec2) -> f32 {
        let dir = eye - pivot;
        if dir.length_squared() < 1e-6 {
            return 1.0;
        }
        let margin = 0.30;
        let mut best_t = 1.0f32;
        for &r in &self.cam_rects {
            let min = r.min - Vec2::splat(margin);
            let max = r.max + Vec2::splat(margin);
            if let Some(t) = ray_aabb_2d(pivot, dir, min, max)
                && t < best_t
            {
                best_t = t;
            }
        }
        best_t.clamp(0.22, 1.0)
    }
}

/// Пересечение отрезка `origin + t * dir`, `t ∈ [0, 1]`, с 2D AABB `[min, max]`.
fn ray_aabb_2d(origin: Vec2, dir: Vec2, min: Vec2, max: Vec2) -> Option<f32> {
    let mut tmin = 0.0f32;
    let mut tmax = 1.0f32;
    for axis in 0..2 {
        let (o, d, lo, hi) = if axis == 0 {
            (origin.x, dir.x, min.x, max.x)
        } else {
            (origin.y, dir.y, min.y, max.y)
        };
        if d.abs() < 1e-8 {
            if o < lo || o > hi {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (lo - o) * inv;
            let mut t2 = (hi - o) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    if tmin > 0.0 && tmin <= 1.0 {
        Some(tmin)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_slides_along_building_wall_instead_of_entering() {
        let col = WorldColliders {
            rects: vec![Rect::from_corners(Vec2::new(0.0, 0.0), Vec2::new(10.0, 10.0))],
            cam_rects: vec![Rect::from_corners(Vec2::new(0.0, 0.0), Vec2::new(10.0, 10.0))],
            ..default()
        };
        let prev = Vec2::new(-1.0, 5.0);
        let desired = Vec2::new(0.5, 6.0);
        let (resolved, y) = col.resolve_player(prev, desired, None);
        assert!((resolved.x - (-PLAYER_RADIUS)).abs() < 1e-4);
        assert!((resolved.y - 6.0).abs() < 1e-4);
        assert_eq!(y, 0.0);
    }

    #[test]
    fn camera_ray_clips_at_wall_margin() {
        let col = WorldColliders {
            cam_rects: vec![Rect::from_corners(Vec2::new(2.0, -5.0), Vec2::new(8.0, 5.0))],
            ..default()
        };
        let t = col.clip_camera_ray(Vec2::new(0.0, 0.0), Vec2::new(4.0, 0.0));
        // Стена с отступом 0.30 начинается на x = 1.70 → t = 1.70 / 4.0 = 0.425.
        assert!((t - 0.425).abs() < 1e-3, "unexpected t={t}");
    }
}
