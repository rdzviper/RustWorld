//! RustWorld — a procedurally generated 3D summer city built with Bevy.
//!
//! Module architecture (see README.md for the full picture):
//!   * `config`  — tunables & startup phase ordering
//!   * `util`    — deterministic RNG, colour helpers
//!   * `plan`    — pure-data city plan (river geometry, roads, buildings, props)
//!   * `world`   — terrain, river and civil infrastructure meshes
//!   * `city`    — materials, buildings, props, vegetation
//!   * `env`     — sky shader, day–night lighting and water animation
//!   * `camera`  — orbit camera & controls
//!   * `state`   — game states (`Menu` / `Playing`)
//!   * `menu`    — main-menu overlay (UI)
//!   * `ui`      — in-game HUD
//!   * `dev`     — CLI flags for screenshots, benchmarking, time control

mod audio;
mod camera;
mod city;
mod config;
mod dev;
mod env;
mod folomkin;
#[allow(dead_code)]
mod gameplay;
mod island;
mod menu;
mod plan;
mod player;
mod state;
mod ui;
mod util;
mod wildlife;
mod world;

use bevy::asset::AssetMetaCheck;
use bevy::prelude::*;
use bevy::window::WindowResolution;

use audio::AudioPlugin;
use city::CityPlugin;
#[cfg(not(target_arch = "wasm32"))]
use config::{WINDOW_HEIGHT, WINDOW_WIDTH};
use config::{SetupSet, WINDOW_TITLE};
use dev::DevPlugin;
use island::IslandPlugin;
use menu::MenuPlugin;
use player::PlayerPlugin;
use state::GameStatePlugin;
use ui::UiPlugin;
use wildlife::WildlifePlugin;
use world::WorldPlugin;

fn main() {
    // Parse CLI options before the app is built: they influence the initial
    // game state, camera rig, HUD preference and time of day.
    let dev_opts = dev::parse_args();
    #[cfg(target_arch = "wasm32")]
    let primary_window = {
        // На WQHD+ телефонах (DPR 3.5–4.0, например Xiaomi Mi 11 Pro) рендер в полном
        // физическом разрешении переполняет VRAM WebGPU — ограничиваем scale factor до 1.5.
        let mut resolution = WindowResolution::default();
        if let Some(w) = web_sys::window() {
            let dpr = w.device_pixel_ratio();
            let css_w = w.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1200.0);
            let css_h = w.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(800.0);
            if (css_w < 900.0 || css_h < 560.0) && dpr > 1.75 {
                resolution = resolution.with_scale_factor_override(1.5);
            }
        }
        Window {
            title: WINDOW_TITLE.to_string(),
            canvas: Some("#bevy".into()),
            fit_canvas_to_parent: true,
            prevent_default_event_handling: true,
            resolution,
            ..default()
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    let primary_window = {
        let render_scale = dev_opts.render_scale.unwrap_or(1.0);
        let scaled_width = (WINDOW_WIDTH as f32 * render_scale).max(320.0) as u32;
        let scaled_height = (WINDOW_HEIGHT as f32 * render_scale).max(240.0) as u32;
        Window {
            title: WINDOW_TITLE.to_string(),
            resolution: WindowResolution::new(scaled_width, scaled_height),
            ..default()
        }
    };

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin {
                meta_check: AssetMetaCheck::Never,
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(primary_window),
                ..default()
            }),
    )
    .insert_resource(dev_opts)
    .configure_sets(
        Startup,
        (
            SetupSet::Materials,
            SetupSet::Plan,
            SetupSet::Terrain,
            SetupSet::Infrastructure,
            SetupSet::Buildings,
            SetupSet::Props,
            SetupSet::Vegetation,
            SetupSet::Environment,
            SetupSet::Camera,
            SetupSet::Hud,
        )
            .chain(),
    )
    .add_plugins((
        env::EnvPlugin,
        AudioPlugin,
        // Upstream GameplayPlugin ("Press E" on lamps) intentionally omitted in Folomkin Life.
        // The island creates the CityRoot parent, terrain, water, vegetation and industry;
        // it must be built before WorldPlugin/CityPlugin spawn the city's children.
        IslandPlugin,
        WorldPlugin,
        CityPlugin,
        camera::CameraPlugin,
        // State must exist before MenuPlugin/UiPlugin add OnEnter systems.
        GameStatePlugin,
        MenuPlugin,
        PlayerPlugin,
        WildlifePlugin,
        UiPlugin,
        folomkin::FolomkinGamePlugin,
        // DevPlugin needs DayCycle (EnvPlugin) and HudPrefs (UiPlugin).
        DevPlugin,
    ));
    app.run();
}
