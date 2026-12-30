//! Генерация заказов («Жирный заказик»), таймеры отклика/доставки и 3D-маяки.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::island::{CITY_SCALE, CITY_X, CITY_Z, IND_X0, IND_X1, IND_Z0, IND_Z1};
use crate::plan::{BuildingStyle, CityPlan};
use crate::player::Player;
use crate::state::GameState;
use crate::util::rng::Rng;

use super::dubrovka::DubrovkaMission;
use super::mobile::MobileInput;
use super::storage::{DostavistaProfile, save_profile};
use super::{ActiveModal, ShiftState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderTier {
    Small,
    Normal,
    Fat,
}

impl OrderTier {
    pub fn label(self) -> &'static str {
        match self {
            OrderTier::Small => "Мелкий заказик",
            OrderTier::Normal => "Нормальный заказик",
            OrderTier::Fat => "ЖИРНЫЙ ЗАКАЗИК",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderStage {
    Pickup,
    Deliver,
}

#[derive(Clone, Debug)]
pub struct Order {
    pub pickup: Vec2,
    pub dropoff: Vec2,
    pub pickup_zone: &'static str,
    pub dropoff_zone: &'static str,
    pub tier: OrderTier,
    pub stage: OrderStage,
    pub reward_rub: i32,
    pub reward_rating: i32,
    pub time_left: f32,
    pub total_time: f32,
    pub deliver_time: f32,
}

impl Order {
    pub fn target_pos(&self) -> Vec2 {
        match self.stage {
            OrderStage::Pickup => self.pickup,
            OrderStage::Deliver => self.dropoff,
        }
    }

    pub fn target_zone(&self) -> &'static str {
        match self.stage {
            OrderStage::Pickup => self.pickup_zone,
            OrderStage::Deliver => self.dropoff_zone,
        }
    }
}

#[derive(Resource)]
pub struct ActiveOrder {
    pub current: Option<Order>,
    pub respawn_timer: f32,
    pub spots: Vec<(Vec2, &'static str)>,
    rng: Rng,
}

impl Default for ActiveOrder {
    fn default() -> Self {
        Self {
            current: None,
            respawn_timer: 1.5,
            spots: Vec::new(),
            rng: Rng::new(0xF010_4B1A_2026_1229),
        }
    }
}

#[derive(Component)]
pub struct OrderBeam;

#[derive(Component)]
pub struct OrderRing;

#[derive(Resource)]
pub struct OrderBeaconMaterials {
    pickup_normal: Handle<StandardMaterial>,
    pickup_fat: Handle<StandardMaterial>,
    deliver: Handle<StandardMaterial>,
}

fn zone_name(style: BuildingStyle) -> &'static str {
    match style {
        BuildingStyle::Manor => "Усадьба Мэра",
        BuildingStyle::CivicHall => "Ратуша",
        BuildingStyle::CivicTheater => "Театр",
        BuildingStyle::Historic => "Исторический центр",
        BuildingStyle::Tower => "Деловой квартал",
        BuildingStyle::Mall => "Торговый квартал",
        BuildingStyle::Cottage => "Пригород",
        BuildingStyle::PanelBlock => "Спальный район",
    }
}

/// Собирает точки забора/доставки перед входами зданий из `CityPlan` + промзону.
pub fn init_order_spots(plan: Res<CityPlan>, mut orders: ResMut<ActiveOrder>) {
    let mut spots = Vec::new();
    for b in &plan.buildings {
        let half = b.facing.footprint_half(b.width, b.depth);
        let dir = b.facing.dir();
        // Точка на 3.5 м перед фасадом здания, в мировых координатах.
        let local = b.pos + dir * (dir.x.abs() * half.x + dir.y.abs() * half.y + 3.5);
        let world = Vec2::new(CITY_X + local.x * CITY_SCALE, CITY_Z + local.y * CITY_SCALE);
        spots.push((world, zone_name(b.style)));
    }
    // Две точки на промзоне (настоящий «дальняк» для жирных заказиков).
    spots.push((
        Vec2::new((IND_X0 + IND_X1) * 0.5 - 35.0, (IND_Z0 + IND_Z1) * 0.5),
        "Промзона (склады)",
    ));
    spots.push((
        Vec2::new((IND_X0 + IND_X1) * 0.5 + 35.0, (IND_Z0 + IND_Z1) * 0.5),
        "Промзона (ТЭЦ)",
    ));
    orders.spots = spots;
    info!("folomkin: indexed {} courier spots", orders.spots.len());
}

pub fn spawn_order_beacons(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let pickup_normal = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.82, 0.2, 0.32),
        emissive: LinearRgba::rgb(2.2, 1.6, 0.2),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let pickup_fat = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.55, 0.08, 0.42),
        emissive: LinearRgba::rgb(3.5, 1.7, 0.15),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let deliver = materials.add(StandardMaterial {
        base_color: Color::srgba(0.18, 0.92, 0.45, 0.36),
        emissive: LinearRgba::rgb(0.3, 2.6, 0.85),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });

    commands.spawn((
        Name::new("OrderBeaconBeam"),
        OrderBeam,
        NotShadowCaster,
        Mesh3d(meshes.add(Cylinder::new(0.45, 58.0))),
        MeshMaterial3d(pickup_normal.clone()),
        Transform::from_xyz(0.0, 29.0, 0.0),
        Visibility::Hidden,
    ));
    commands.spawn((
        Name::new("OrderBeaconRing"),
        OrderRing,
        NotShadowCaster,
        Mesh3d(meshes.add(Cylinder::new(2.8, 0.12))),
        MeshMaterial3d(pickup_normal.clone()),
        Transform::from_xyz(0.0, 0.18, 0.0),
        Visibility::Hidden,
    ));

    commands.insert_resource(OrderBeaconMaterials {
        pickup_normal,
        pickup_fat,
        deliver,
    });
}

/// Расчёт класса, награды и таймеров заказа по дистанции между забором и доставкой.
pub fn classify_order(distance: f32, jitter: f32) -> (OrderTier, i32, i32, f32, f32) {
    let j = jitter.clamp(0.0, 1.0);
    if distance >= 240.0 {
        let rub = (900.0 + j * 450.0).round() as i32;
        (OrderTier::Fat, rub, 55, 65.0, 85.0)
    } else if distance >= 120.0 {
        let rub = (500.0 + j * 200.0).round() as i32;
        (OrderTier::Normal, rub, 25, 55.0, 65.0)
    } else {
        let rub = (250.0 + j * 100.0).round() as i32;
        (OrderTier::Small, rub, 10, 45.0, 45.0)
    }
}

fn generate_order(orders: &mut ActiveOrder, player_pos: Vec2) -> Option<Order> {
    let n = orders.spots.len();
    if n < 2 {
        return None;
    }
    // Хотим чаще подкидывать дальние «жирные» заказики (~35% попыток ищем дальняк).
    let want_fat = orders.rng.chance(0.35);
    let mut best: Option<(Vec2, &'static str, Vec2, &'static str, f32)> = None;

    for _ in 0..24 {
        let i = orders.rng.index(n);
        let j = orders.rng.index(n);
        if i == j {
            continue;
        }
        let (p, p_zone) = orders.spots[i];
        let (d, d_zone) = orders.spots[j];
        let to_pickup = p.distance(player_pos);
        let dist = p.distance(d);
        if !(35.0..=260.0).contains(&to_pickup) || dist < 55.0 {
            continue;
        }
        if want_fat && dist >= 240.0 {
            best = Some((p, p_zone, d, d_zone, dist));
            break;
        }
        if best.is_none() || (want_fat && dist > best.as_ref().unwrap().4) {
            best = Some((p, p_zone, d, d_zone, dist));
            if !want_fat {
                break;
            }
        }
    }

    let (pickup, pickup_zone, dropoff, dropoff_zone, dist) = best?;
    let jitter = orders.rng.unit();
    let (tier, reward_rub, reward_rating, pickup_time, deliver_time) =
        classify_order(dist, jitter);

    Some(Order {
        pickup,
        dropoff,
        pickup_zone,
        dropoff_zone,
        tier,
        stage: OrderStage::Pickup,
        reward_rub,
        reward_rating,
        time_left: pickup_time,
        total_time: pickup_time,
        deliver_time,
    })
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_orders(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameState>>,
    mut shift: ResMut<ShiftState>,
    mut profile: ResMut<DostavistaProfile>,
    mut orders: ResMut<ActiveOrder>,
    dubrovka: Res<DubrovkaMission>,
    mut mobile: ResMut<MobileInput>,
    beacon_mats: Res<OrderBeaconMaterials>,
    player_q: Query<&Transform, With<Player>>,
    mut beam_q: Query<
        (
            &mut Transform,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        (With<OrderBeam>, Without<Player>, Without<OrderRing>),
    >,
    mut ring_q: Query<
        (
            &mut Transform,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        (With<OrderRing>, Without<Player>, Without<OrderBeam>),
    >,
) {
    let dt = time.delta_secs().min(0.1);
    shift.near_order = false;

    if *state.get() != GameState::Playing || shift.is_terminal() || dubrovka.is_active() {
        if let Ok((_, mut vis, _)) = beam_q.single_mut() {
            *vis = Visibility::Hidden;
        }
        if let Ok((_, mut vis, _)) = ring_q.single_mut() {
            *vis = Visibility::Hidden;
        }
        return;
    }

    let Ok(player_tf) = player_q.single() else {
        return;
    };
    let player_xz = Vec2::new(player_tf.translation.x, player_tf.translation.z);

    // 1. Спавн нового заказа, если текущего нет.
    if orders.current.is_none() {
        orders.respawn_timer -= dt;
        if orders.respawn_timer <= 0.0
            && let Some(order) = generate_order(&mut orders, player_xz)
        {
            let msg = match order.tier {
                OrderTier::Fat => format!(
                    "ЖИРНЫЙ ЗАКАЗИК за {} ₽! Забрать: {} — кто успел, тот и забрал!",
                    order.reward_rub, order.pickup_zone
                ),
                _ => format!(
                    "{} ({} ₽) — забрать: {}",
                    order.tier.label(),
                    order.reward_rub,
                    order.pickup_zone
                ),
            };
            shift.toast(msg);
            orders.current = Some(order);
        }
    }

    // 2. Тик таймера и проверка подбора/доставки.
    let mut clear_order = false;
    if let Some(order) = orders.current.as_mut() {
        order.time_left -= dt;
        if order.time_left <= 0.0 {
            match order.stage {
                OrderStage::Pickup => {
                    shift.shift_rating = (shift.shift_rating - 5).max(0);
                    shift.toast("Проворонил заказик — забрал другой курьер (−5 рейтинга)");
                }
                OrderStage::Deliver => {
                    shift.shift_rating = (shift.shift_rating - 10).max(0);
                    shift.toast("Заказик остыл — клиент отменил доставку (−10 рейтинга)");
                }
            }
            clear_order = true;
        } else if shift.modal == ActiveModal::None {
            let target = order.target_pos();
            let dist = player_xz.distance(target);
            shift.near_order = dist <= 5.2;
            let triggered = dist <= 3.3
                || (shift.near_order
                    && (keys.just_pressed(KeyCode::KeyE) || mobile.consume_action()));
            if triggered {
                match order.stage {
                    OrderStage::Pickup => {
                        order.stage = OrderStage::Deliver;
                        order.time_left = order.deliver_time;
                        order.total_time = order.deliver_time;
                        let deliver_dist = order.pickup.distance(order.dropoff).round() as i32;
                        shift.toast(format!(
                            "Забрал! Неси в {} ({deliver_dist} м) за {} ₽",
                            order.dropoff_zone, order.reward_rub
                        ));
                    }
                    OrderStage::Deliver => {
                        let fast = order.time_left / order.total_time > 0.35;
                        let rub = if fast {
                            (order.reward_rub as f32 * 1.15).round() as i32
                        } else {
                            order.reward_rub
                        };
                        let rating = order.reward_rating + if fast { 5 } else { 0 };
                        shift.money += rub;
                        shift.shift_earned += rub;
                        shift.shift_rating += rating;
                        shift.shift_delivered += 1;

                        profile.add_order_rating(rating);
                        profile.total_delivered += 1;
                        profile.total_earned += rub;
                        if shift.shift_rating > profile.best_shift_rating {
                            profile.best_shift_rating = shift.shift_rating;
                        }
                        save_profile(&profile);

                        let flair = if fast {
                            " · Тимлид похвалил (быстро)!"
                        } else if order.tier == OrderTier::Fat {
                            " · Норма перевыполнена!"
                        } else {
                            ""
                        };
                        shift.toast(format!("Доставлено! +{rub} ₽ · +{rating} рейтинга{flair}"));
                        clear_order = true;
                    }
                }
            }
        }
    }

    if clear_order {
        orders.current = None;
        orders.respawn_timer = 2.5;
    }

    // 3. Обновляем 3D-маяк.
    if let Some(order) = &orders.current {
        let target = order.target_pos();
        let mat = match (order.stage, order.tier) {
            (OrderStage::Deliver, _) => beacon_mats.deliver.clone(),
            (OrderStage::Pickup, OrderTier::Fat) => beacon_mats.pickup_fat.clone(),
            (OrderStage::Pickup, _) => beacon_mats.pickup_normal.clone(),
        };
        let pulse = 1.0 + 0.14 * (time.elapsed_secs() * 4.5).sin();
        let scale_beam = if order.tier == OrderTier::Fat && order.stage == OrderStage::Pickup {
            1.45
        } else {
            1.0
        };
        if let Ok((mut tf, mut vis, mut m)) = beam_q.single_mut() {
            tf.translation = Vec3::new(target.x, 29.0, target.y);
            tf.scale = Vec3::new(scale_beam, 1.0, scale_beam);
            *vis = Visibility::Visible;
            m.0 = mat.clone();
        }
        if let Ok((mut tf, mut vis, mut m)) = ring_q.single_mut() {
            tf.translation = Vec3::new(target.x, 0.18, target.y);
            tf.scale = Vec3::new(pulse, 1.0, pulse);
            *vis = Visibility::Visible;
            m.0 = mat;
        }
    } else {
        if let Ok((_, mut vis, _)) = beam_q.single_mut() {
            *vis = Visibility::Hidden;
        }
        if let Ok((_, mut vis, _)) = ring_q.single_mut() {
            *vis = Visibility::Hidden;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_tiers_scale_with_distance() {
        let (t1, r1, pts1, _, _) = classify_order(80.0, 0.5);
        let (t2, r2, pts2, _, _) = classify_order(180.0, 0.5);
        let (t3, r3, pts3, _, _) = classify_order(300.0, 0.5);
        assert_eq!(t1, OrderTier::Small);
        assert_eq!(t2, OrderTier::Normal);
        assert_eq!(t3, OrderTier::Fat);
        assert!(r1 < r2 && r2 < r3);
        assert!(pts1 < pts2 && pts2 < pts3);
    }
}
