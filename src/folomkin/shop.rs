//! Магазин «Пятёрочка» в центре города и покупка вкусняшек.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::island::{CITY_SCALE, CITY_X, CITY_Z};
use crate::player::Player;
use crate::state::GameState;

use super::mobile::MobileInput;
use super::storage::{DostavistaProfile, save_profile};
use super::{ActiveModal, ShiftState};

/// Центр здания «Пятёрочка» (мировые координаты: справа от старта курьера, между набережной и улицей).
pub const SHOP_CENTER: Vec2 = Vec2::new(CITY_X + 24.0 * CITY_SCALE, CITY_Z + 31.5 * CITY_SCALE);
/// Точка входа перед дверями «Пятёрочки» (фасад смотрит на -X, к бульвару).
pub const SHOP_ENTRANCE: Vec2 = Vec2::new(SHOP_CENTER.x - 6.8, SHOP_CENTER.y);

pub struct SnackItem {
    pub name: &'static str,
    pub lore: &'static str,
    pub effect: &'static str,
    pub price: i32,
    pub satiety: f32,
    pub bladder: f32,
    pub chicory_secs: f32,
    pub bonus_rating: i32,
}

pub const SNACKS: [SnackItem; 4] = [
    SnackItem {
        name: "Булочка к чаю",
        lore: "Классика обзора покупок из Пятёрочки",
        effect: "+25% сытости",
        price: 120,
        satiety: 25.0,
        bladder: 0.0,
        chicory_secs: 0.0,
        bonus_rating: 0,
    },
    SnackItem {
        name: "Кружка цикория",
        lore: "Напиток здоровых людей, без кофеина (мочегонный!)",
        effect: "+20% сытости · 20с бег +15% · +22% пузырь",
        price: 200,
        satiety: 20.0,
        bladder: 22.0,
        chicory_secs: 20.0,
        bonus_rating: 0,
    },
    SnackItem {
        name: "Хрючево дня",
        lore: "Гречка с сосиской и бананами — Шурка Гурманыч одобряет",
        effect: "+60% сытости",
        price: 340,
        satiety: 60.0,
        bladder: 6.0,
        chicory_secs: 0.0,
        bonus_rating: 0,
    },
    SnackItem {
        name: "Сет «Луксури Лайф»",
        lore: "Бутербродик с красной икрой — рациональные инвестиции",
        effect: "100% сытости · +20 рейтинга Достависты",
        price: 600,
        satiety: 100.0,
        bladder: 8.0,
        chicory_secs: 0.0,
        bonus_rating: 20,
    },
];

/// Покупка вкусняшки по индексу в `SNACKS`. Возвращает true при успехе.
pub fn buy_snack(shift: &mut ShiftState, profile: &mut DostavistaProfile, idx: usize) -> bool {
    let Some(item) = SNACKS.get(idx) else {
        return false;
    };
    if shift.money < item.price {
        shift.toast(format!("Не хватает денег на «{}» (нужно {} ₽)", item.name, item.price));
        return false;
    }
    shift.money -= item.price;
    shift.satiety = (shift.satiety + item.satiety).min(100.0);
    if item.bladder > 0.0 {
        shift.bladder = (shift.bladder + item.bladder).min(100.0);
    }
    if item.chicory_secs > 0.0 {
        shift.chicory_timer = shift.chicory_timer.max(item.chicory_secs);
    }
    if item.bonus_rating > 0 {
        shift.shift_rating += item.bonus_rating;
        profile.total_rating += item.bonus_rating;
        if shift.shift_rating > profile.best_shift_rating {
            profile.best_shift_rating = shift.shift_rating;
        }
        save_profile(profile);
    }
    shift.toast(format!("Купил «{}» за {} ₽! {}", item.name, item.price, item.effect));
    true
}

/// Спавн одного узнаваемого магазина «Пятёрочка» в центре города + маркер входа.
pub fn spawn_pyaterochka(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let wall_white = materials.add(StandardMaterial {
        base_color: Color::srgb(0.94, 0.93, 0.90),
        perceptual_roughness: 0.75,
        ..default()
    });
    let red_brand = materials.add(StandardMaterial {
        base_color: Color::srgb(0.89, 0.12, 0.14),
        emissive: LinearRgba::rgb(0.9, 0.08, 0.1),
        perceptual_roughness: 0.4,
        ..default()
    });
    let green_brand = materials.add(StandardMaterial {
        base_color: Color::srgb(0.26, 0.69, 0.16),
        emissive: LinearRgba::rgb(0.18, 0.85, 0.14),
        perceptual_roughness: 0.45,
        ..default()
    });
    let sign_white = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        emissive: LinearRgba::rgb(2.4, 2.4, 2.4),
        perceptual_roughness: 0.3,
        ..default()
    });
    let glass = materials.add(StandardMaterial {
        base_color: Color::srgb(0.12, 0.24, 0.28),
        emissive: LinearRgba::rgb(0.45, 0.42, 0.30),
        perceptual_roughness: 0.15,
        metallic: 0.3,
        ..default()
    });
    let apron_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.76, 0.75, 0.72),
        perceptual_roughness: 0.9,
        ..default()
    });
    let roof_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.32, 0.34, 0.36),
        perceptual_roughness: 0.9,
        ..default()
    });
    let beacon_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.26, 0.85, 0.22, 0.28),
        emissive: LinearRgba::rgb(0.25, 2.2, 0.25),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });

    commands
        .spawn((
            Name::new("PyaterochkaStore"),
            Transform::from_xyz(SHOP_CENTER.x, 0.0, SHOP_CENTER.y),
            Visibility::default(),
        ))
        .with_children(|p| {
            // Плитка вокруг входа.
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(14.5, 0.16, 15.0))),
                MeshMaterial3d(apron_mat),
                Transform::from_xyz(-1.2, 0.08, 0.0),
            ));
            // Основное здание магазина (10.2 x 4.4 x 12.4 м).
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(10.2, 4.4, 12.4))),
                MeshMaterial3d(wall_white),
                Transform::from_xyz(0.0, 2.2, 0.0),
            ));
            // Крыша.
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(10.5, 0.25, 12.7))),
                MeshMaterial3d(roof_mat),
                Transform::from_xyz(0.0, 4.52, 0.0),
            ));
            // Фирменный красный фриз по периметру.
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(10.7, 1.05, 12.9))),
                MeshMaterial3d(red_brand.clone()),
                Transform::from_xyz(0.0, 3.85, 0.0),
            ));
            // Фирменная зелёная полоса снизу фриза.
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(10.76, 0.22, 12.96))),
                MeshMaterial3d(green_brand.clone()),
                Transform::from_xyz(0.0, 3.22, 0.0),
            ));
            // Витрины и входные стеклянные двери на западном фасаде (-X).
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.14, 2.4, 3.0))),
                MeshMaterial3d(glass.clone()),
                Transform::from_xyz(-5.12, 1.36, 0.0),
            ));
            for sz in [-4.0f32, 4.0] {
                p.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.14, 2.1, 3.4))),
                    MeshMaterial3d(glass.clone()),
                    Transform::from_xyz(-5.12, 1.55, sz),
                ));
            }
            // Козырёк над входом.
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(2.0, 0.2, 4.2))),
                MeshMaterial3d(red_brand.clone()),
                Transform::from_xyz(-6.0, 2.85, 0.0),
            ));

            // Светящаяся эмблема «5» с зелёным листком над входом (смотрит в -X).
            p.spawn((
                Mesh3d(meshes.add(Cylinder::new(1.05, 0.18))),
                MeshMaterial3d(red_brand),
                Transform::from_xyz(-5.45, 4.55, 0.0)
                    .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
            ));
            // Зелёный листок сверху справа от «5».
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.22, 0.42, 0.62))),
                MeshMaterial3d(green_brand),
                Transform::from_xyz(-5.48, 5.65, -0.35)
                    .with_rotation(Quat::from_rotation_x(-0.45)),
            ));
            // Цифра «5» из 5 светящихся белых брусков на эмблеме.
            for (dy, dz, sy, sz) in [
                (0.55f32, 0.0f32, 0.20f32, 0.90f32), // верхняя перекладина
                (0.28, 0.35, 0.50, 0.20),            // левая верхняя стойка
                (0.02, 0.0, 0.20, 0.90),             // средняя перекладина
                (-0.26, -0.35, 0.52, 0.20),          // правая нижняя стойка
                (-0.54, 0.0, 0.20, 0.90),            // нижняя перекладина
            ] {
                p.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.10, sy, sz))),
                    MeshMaterial3d(sign_white.clone()),
                    Transform::from_xyz(-5.58, 4.55 + dy, dz),
                ));
            }
            // Тёплый свет у входа вечером/ночью.
            p.spawn((
                PointLight {
                    color: Color::srgb(1.0, 0.92, 0.78),
                    intensity: 420_000.0,
                    range: 24.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(-6.5, 3.2, 0.0),
            ));
        });

    // Входное кольцо и заметный зелёный луч над «Пятёрочкой».
    commands.spawn((
        Name::new("PyaterochkaEntranceRing"),
        NotShadowCaster,
        Mesh3d(meshes.add(Cylinder::new(2.3, 0.10))),
        MeshMaterial3d(beacon_mat.clone()),
        Transform::from_xyz(SHOP_ENTRANCE.x, 0.18, SHOP_ENTRANCE.y),
    ));
    commands.spawn((
        Name::new("PyaterochkaBeacon"),
        NotShadowCaster,
        Mesh3d(meshes.add(Cylinder::new(0.28, 42.0))),
        MeshMaterial3d(beacon_mat),
        Transform::from_xyz(SHOP_CENTER.x, 26.0, SHOP_CENTER.y),
    ));
}

pub fn update_shop_interaction(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameState>>,
    mut shift: ResMut<ShiftState>,
    mut profile: ResMut<DostavistaProfile>,
    mut mobile: ResMut<MobileInput>,
    player_q: Query<&Transform, With<Player>>,
) {
    if *state.get() != GameState::Playing || shift.is_terminal() {
        shift.near_shop = false;
        if shift.modal == ActiveModal::Shop {
            shift.modal = ActiveModal::None;
        }
        return;
    }

    let Ok(player_tf) = player_q.single() else {
        return;
    };
    let player_xz = Vec2::new(player_tf.translation.x, player_tf.translation.z);
    shift.near_shop = player_xz.distance(SHOP_ENTRANCE) <= 5.2;

    if shift.modal == ActiveModal::Shop {
        if keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::KeyE) {
            shift.modal = ActiveModal::None;
            shift.esc_cooldown = 2;
            return;
        }
        for (idx, key) in [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
        ]
        .into_iter()
        .enumerate()
        {
            if keys.just_pressed(key) {
                buy_snack(&mut shift, &mut profile, idx);
            }
        }
    } else if shift.modal == ActiveModal::None
        && shift.near_shop
        && (keys.just_pressed(KeyCode::KeyE) || mobile.consume_action())
    {
        shift.modal = ActiveModal::Shop;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buying_snack_deducts_money_and_restores_satiety() {
        let mut s = ShiftState {
            money: 250,
            satiety: 40.0,
            ..default()
        };
        let mut p = DostavistaProfile::default();
        assert!(buy_snack(&mut s, &mut p, 1)); // Кружка цикория: 200 ₽
        assert_eq!(s.money, 50);
        assert!((s.satiety - 60.0).abs() < 1e-4);
        assert!(s.chicory_timer >= 19.9);
        assert!(!buy_snack(&mut s, &mut p, 0)); // Не хватает 120 ₽
    }
}
