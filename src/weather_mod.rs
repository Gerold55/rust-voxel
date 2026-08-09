use bevy::prelude::*;
use rand::Rng;
use serde::Deserialize;
use std::{f32::consts::PI, fs, path::PathBuf};
use crate::block::QuadMeshBuilder;

pub struct WeatherModPlugin;

impl Plugin for WeatherModPlugin {
    fn build(&self, app: &mut App) {
        let config = WeatherModConfig::load("craft_and_ruin");

        app.insert_resource(DayNightCycle {
            day_length_seconds: config.day_length_seconds,
            time_of_day: config.start_time_of_day,
            total_elapsed_time: config.start_time_of_day * config.day_length_seconds,
            current_phase_index: 0,
        })
        .insert_resource(WeatherState {
            current: WeatherType::Clear,
            timer: Timer::from_seconds(config.weather_check_interval_seconds, TimerMode::Repeating),
        })
        .insert_resource(config)
        .add_systems(Startup, setup_celestial_bodies)
        .add_systems(
            Update,
            (
                day_night_cycle_system,
                weather_update_system,
                sync_celestial_position_system,
            ),
        );
    }
}

// ==========================================
// CONFIG & DATA STRUCTURES
// ==========================================

#[derive(Resource, Deserialize, Debug, Clone)]
pub struct WeatherModConfig {
    pub day_length_seconds: f32,
    pub start_time_of_day: f32,
    pub weather_check_interval_seconds: f32,
    pub clear_weather_chance: f32,
    pub rain_weather_chance: f32,
    pub thunderstorm_chance: f32,
    pub day_sky_color: [f32; 3],
    pub sunset_sky_color: [f32; 3],
    pub night_sky_color: [f32; 3],
    pub max_sun_illuminance: f32,
    pub max_ambient_brightness: f32,
    pub min_ambient_brightness: f32,
    pub sun_texture: String,
    pub moon_textures: Vec<String>,
}

impl WeatherModConfig {
    pub fn load(game_id: &str) -> Self {
        let config_path = PathBuf::from("games")
            .join(game_id)
            .join("mods")
            .join("weather")
            .join("weather.json");

        if config_path.exists() {
            if let Ok(content) = fs::read_to_string(&config_path) {
                if let Ok(config) = serde_json::from_str::<WeatherModConfig>(&content) {
                    println!("[Weather Mod] Loaded weather config.");
                    return config;
                }
            }
        }

        Self::default()
    }
}

impl Default for WeatherModConfig {
    fn default() -> Self {
        Self {
            day_length_seconds: 600.0,
            start_time_of_day: 0.2,
            weather_check_interval_seconds: 180.0,
            clear_weather_chance: 0.65,
            rain_weather_chance: 0.25,
            thunderstorm_chance: 0.10,
            day_sky_color: [0.45, 0.70, 1.0],
            sunset_sky_color: [0.85, 0.45, 0.25],
            night_sky_color: [0.01, 0.02, 0.05],
            max_sun_illuminance: 100000.0,
            max_ambient_brightness: 2500.0,
            min_ambient_brightness: 300.0,
            sun_texture: "sun.png".to_string(),
            moon_textures: vec![
                "moon_1_classic.png".to_string(),
                "moon_2_classic.png".to_string(),
                "moon_3_classic.png".to_string(),
                "moon_4_classic.png".to_string(),
                "moon_5_classic.png".to_string(),
                "moon_6_classic.png".to_string(),
                "moon_7_classic.png".to_string(),
                "moon_8_classic.png".to_string(),
            ],
        }
    }
}

#[derive(Resource)]
pub struct DayNightCycle {
    pub day_length_seconds: f32,
    pub time_of_day: f32,
    pub total_elapsed_time: f32,
    pub current_phase_index: usize,
}

#[derive(Resource)]
pub struct MoonPhaseMaterials {
    pub handles: Vec<Handle<StandardMaterial>>,
}

#[derive(Component)]
pub struct CelestialPivot;

#[derive(Component)]
pub struct SunBody;

#[derive(Component)]
pub struct MoonBody;

#[derive(Component)]
pub struct StarfieldDome;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherType {
    Clear,
    Rain,
    Thunderstorm,
}

#[derive(Resource)]
pub struct WeatherState {
    pub current: WeatherType,
    pub timer: Timer,
}

fn resolve_mod_asset_path(filename: &str) -> String {
    format!("games/craft_and_ruin/mods/weather/{}", filename)
}

fn setup_celestial_bodies(
    mut commands: Commands,
    config: Res<WeatherModConfig>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let orbit_distance = 300.0;

    let mut moon_mat_handles = Vec::new();
    for tex_path in &config.moon_textures {
        let full_path = resolve_mod_asset_path(tex_path);
        let mat = materials.add(StandardMaterial {
            base_color_texture: Some(asset_server.load(full_path)),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            cull_mode: None,
            fog_enabled: false,
            ..default()
        });
        moon_mat_handles.push(mat);
    }

    let initial_moon_mat = if !moon_mat_handles.is_empty() {
        moon_mat_handles[0].clone()
    } else {
        materials.add(StandardMaterial::default())
    };

    commands.insert_resource(MoonPhaseMaterials {
        handles: moon_mat_handles,
    });

    let orbit_tilt = Quat::from_rotation_x(20.0f32.to_radians());
    let pivot = commands
        .spawn((
            CelestialPivot,
            Transform::from_rotation(orbit_tilt),
            Visibility::default(),
        ))
        .id();

    let sun_mesh = meshes.add(Mesh::from(Cuboid::new(24.0, 24.0, 0.1)));
    let sun_mat = materials.add(StandardMaterial {
        base_color_texture: Some(asset_server.load(resolve_mod_asset_path(&config.sun_texture))),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        fog_enabled: false,
        ..default()
    });

    let sun_entity = commands
        .spawn((
            SunBody,
            Mesh3d(sun_mesh),
            MeshMaterial3d(sun_mat),
            Transform::from_xyz(orbit_distance, 0.0, 0.0)
                .looking_at(Vec3::ZERO, Vec3::Y),
            DirectionalLight {
                shadows_enabled: true,
                illuminance: config.max_sun_illuminance,
                color: Color::srgb(1.0, 0.98, 0.92),
                ..default()
            },
        ))
        .id();

    let moon_mesh = meshes.add(Mesh::from(Cuboid::new(20.0, 20.0, 0.1)));

    let moon_entity = commands
        .spawn((
            MoonBody,
            Mesh3d(moon_mesh),
            MeshMaterial3d(initial_moon_mat),
            Transform::from_xyz(-orbit_distance, 0.0, 0.0)
                .looking_at(Vec3::ZERO, Vec3::Y),
            DirectionalLight {
                shadows_enabled: true,
                illuminance: 0.0,
                color: Color::srgb(0.6, 0.75, 1.0),
                ..default()
            },
        ))
        .id();

    commands.entity(pivot).add_children(&[sun_entity, moon_entity]);

    let star_mesh = generate_procedural_starfield_mesh(800, 420.0, 1.2);
    let star_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 1.0, 0.0),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        fog_enabled: false,
        ..default()
    });

    commands.spawn((
        StarfieldDome,
        Mesh3d(meshes.add(star_mesh)),
        MeshMaterial3d(star_mat),
        Transform::IDENTITY,
    ));
}

fn generate_procedural_starfield_mesh(count: usize, radius: f32, star_size: f32) -> Mesh {
    let mut builder = QuadMeshBuilder::default();
    let mut rng = rand::thread_rng();

    for _ in 0..count {
        let theta = rng.gen_range(0.0..std::f32::consts::TAU);
        let rand_val: f32 = rng.gen_range(0.0..1.0);
        let phi = (1.0 - 2.0 * rand_val).acos();

        let x = radius * phi.sin() * theta.cos();
        let y = radius * phi.sin() * theta.sin();
        let z = radius * phi.cos();

        let pos = Vec3::new(x, y, z);
        let dir_to_center = -pos.normalize();

        let up = if dir_to_center.y.abs() > 0.99 { Vec3::X } else { Vec3::Y };
        let right = dir_to_center.cross(up).normalize() * (star_size * 0.5);
        let up_vec = right.cross(dir_to_center).normalize() * (star_size * 0.5);

        let v0 = (pos - right - up_vec).to_array();
        let v1 = (pos + right - up_vec).to_array();
        let v2 = (pos + right + up_vec).to_array();
        let v3 = (pos - right + up_vec).to_array();

        builder.add_quad([v0, v1, v2, v3], dir_to_center.to_array());
    }

    builder.build()
}

fn day_night_cycle_system(
    time: Res<Time>,
    config: Res<WeatherModConfig>,
    mut cycle: ResMut<DayNightCycle>,
    moon_mats: Res<MoonPhaseMaterials>,
    mut clear_color: ResMut<ClearColor>,
    mut ambient_light: ResMut<AmbientLight>,
    mut pivot_query: Query<&mut Transform, With<CelestialPivot>>,
    mut sun_query: Query<&mut DirectionalLight, (With<SunBody>, Without<MoonBody>)>,
    mut moon_query: Query<
        (&mut DirectionalLight, &mut MeshMaterial3d<StandardMaterial>),
        (With<MoonBody>, Without<SunBody>, Without<StarfieldDome>),
    >,
    star_query: Query<
        &MeshMaterial3d<StandardMaterial>,
        (With<StarfieldDome>, Without<MoonBody>),
    >,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let delta = time.delta_secs();
    cycle.total_elapsed_time += delta;
    cycle.time_of_day = (cycle.time_of_day + delta / cycle.day_length_seconds) % 1.0;

    if !moon_mats.handles.is_empty() {
        let day_count = (cycle.total_elapsed_time / cycle.day_length_seconds).floor() as usize;
        let new_phase_index = day_count % moon_mats.handles.len();

        if new_phase_index != cycle.current_phase_index {
            cycle.current_phase_index = new_phase_index;
            if let Ok((_, mut moon_mat)) = moon_query.get_single_mut() {
                moon_mat.0 = moon_mats.handles[new_phase_index].clone();
                println!("[Weather Mod] Switched Moon Phase to: {} (Day {})", new_phase_index, day_count);
            }
        }
    }

    let angle = cycle.time_of_day * 2.0 * PI;

    if let Ok(mut pivot_transform) = pivot_query.get_single_mut() {
        let tilt = Quat::from_rotation_x(20.0f32.to_radians());
        let spin = Quat::from_rotation_z(angle);
        pivot_transform.rotation = tilt * spin;
    }

    let sun_height = (angle.sin() * 20.0f32.to_radians().cos()).clamp(-1.0, 1.0);

    // Direct Sunlight Intensity
    if let Ok(mut sun_light) = sun_query.get_single_mut() {
        let day_factor = (sun_height * 2.5).clamp(0.0, 1.0);
        sun_light.illuminance = day_factor * config.max_sun_illuminance;
    }

    // Direct Moonlight Intensity
    if let Ok((mut moon_light, _)) = moon_query.get_single_mut() {
        let night_factor = (-sun_height * 2.5).clamp(0.0, 1.0);
        moon_light.illuminance = night_factor * 1200.0;
    }

    // Sky Background Colors
    let day_sky = Color::srgb(config.day_sky_color[0], config.day_sky_color[1], config.day_sky_color[2]);
    let sunset_sky = Color::srgb(config.sunset_sky_color[0], config.sunset_sky_color[1], config.sunset_sky_color[2]);
    let night_sky = Color::srgb(config.night_sky_color[0], config.night_sky_color[1], config.night_sky_color[2]);

    let (current_sky, star_alpha) = if sun_height > 0.15 {
        (day_sky, 0.0)
    } else if sun_height > -0.15 {
        let t = ((sun_height + 0.15) / 0.30).clamp(0.0, 1.0);
        let star_fade = 1.0 - t;
        (sunset_sky.mix(&day_sky, t), star_fade)
    } else {
        let t = ((-sun_height - 0.15) / 0.85).clamp(0.0, 1.0);
        (sunset_sky.mix(&night_sky, t), 1.0)
    };

    clear_color.0 = current_sky;

    // Neutral Ambient Colors (Independent of sky color so shadows keep natural texture colors)
    let day_ambient = Color::srgb(0.92, 0.92, 0.90);     // Neutral daylight fill
    let sunset_ambient = Color::srgb(0.90, 0.65, 0.45);  // Warm sunset ambient
    let night_ambient = Color::srgb(0.25, 0.35, 0.55);   // Soft night ambience

    let ambient_color = if sun_height > 0.15 {
        day_ambient
    } else if sun_height > -0.15 {
        let t = ((sun_height + 0.15) / 0.30).clamp(0.0, 1.0);
        sunset_ambient.mix(&day_ambient, t)
    } else {
        let t = ((-sun_height - 0.15) / 0.85).clamp(0.0, 1.0);
        sunset_ambient.mix(&night_ambient, t)
    };

    let ambient_factor = (sun_height * 2.0).clamp(0.0, 1.0);
    let ambient_brightness = (ambient_factor * config.max_ambient_brightness)
        .clamp(config.min_ambient_brightness, config.max_ambient_brightness);

    ambient_light.color = ambient_color;
    ambient_light.brightness = ambient_brightness;

    if let Ok(star_mat_handle) = star_query.get_single() {
        if let Some(star_mat) = materials.get_mut(&star_mat_handle.0) {
            star_mat.base_color = Color::srgba(1.0, 1.0, 1.0, star_alpha);
        }
    }
}

fn sync_celestial_position_system(
    player_query: Query<&Transform, With<crate::player::Player>>,
    mut celestial_query: Query<
        &mut Transform,
        (
            Or<(With<CelestialPivot>, With<StarfieldDome>)>,
            Without<crate::player::Player>,
        ),
    >,
) {
    let Ok(player_transform) = player_query.get_single() else { return; };

    for mut transform in celestial_query.iter_mut() {
        transform.translation = player_transform.translation;
    }
}

fn weather_update_system(
    time: Res<Time>,
    config: Res<WeatherModConfig>,
    mut weather: ResMut<WeatherState>,
) {
    weather.timer.tick(time.delta());
    if weather.timer.just_finished() {
        let roll = rand::random::<f32>();

        let rain_threshold = config.clear_weather_chance;
        let storm_threshold = config.clear_weather_chance + config.rain_weather_chance;

        weather.current = if roll < rain_threshold {
            WeatherType::Clear
        } else if roll < storm_threshold {
            WeatherType::Rain
        } else {
            WeatherType::Thunderstorm
        };

        println!("[Weather Mod] Current state: {:?}", weather.current);
    }
}