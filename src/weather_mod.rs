use bevy::{
    prelude::*,
    render::{
        mesh::{Indices, PrimitiveTopology},
        render_asset::RenderAssetUsages,
    },
};
use rand::Rng;
use serde::Deserialize;
use std::{fs, path::PathBuf};

use crate::block::QuadMeshBuilder;
use crate::player::Player;

#[derive(Debug, Clone, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum WeatherType {
    #[default]
    Clear,
    Rain,
    Snow,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WeatherDefinition {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub weather_type: WeatherType,
    pub particle_texture: Option<String>,
    pub particle_count: Option<usize>,
    pub fall_speed: Option<f32>,
    pub spawn_radius: Option<f32>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct WeatherConfigFile {
    pub weather: Vec<WeatherDefinition>,
}

#[derive(Resource, Default)]
pub struct WeatherRegistry {
    pub weather_types: Vec<WeatherDefinition>,
    pub active_weather_index: usize,
}

#[derive(Component)]
pub struct WeatherParticleSystem {
    pub weather_type: WeatherType,
    pub fall_speed: f32,
    pub spawn_radius: f32,
}

#[derive(Component)]
pub struct WeatherParticle {
    pub velocity: Vec3,
}

pub struct WeatherModPlugin;

impl Plugin for WeatherModPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WeatherRegistry>()
            .add_systems(Startup, load_weather_mod_system)
            .add_systems(
                Update,
                (
                    toggle_weather_system,
                    update_weather_particles_system,
                    recenter_weather_system,
                ),
            );
    }
}

fn load_weather_mod_system(mut registry: ResMut<WeatherRegistry>, mut commands: Commands) {
    let games_dir = PathBuf::from("games");
    if games_dir.exists() {
        if let Ok(game_entries) = fs::read_dir(&games_dir) {
            for game_entry in game_entries.flatten() {
                let mods_dir = game_entry.path().join("mods");
                if mods_dir.exists() {
                    if let Ok(mod_entries) = fs::read_dir(&mods_dir) {
                        for mod_entry in mod_entries.flatten() {
                            let weather_file = mod_entry.path().join("weather.json");
                            if weather_file.exists() {
                                if let Ok(content) = fs::read_to_string(&weather_file) {
                                    if let Ok(config) = serde_json::from_str::<WeatherConfigFile>(&content) {
                                        println!(
                                            "[Weather Mod Loader] Loaded {} weather effects from: {:?}",
                                            config.weather.len(),
                                            mod_entry.file_name()
                                        );
                                        registry.weather_types.extend(config.weather);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if registry.weather_types.is_empty() {
        registry.weather_types.push(WeatherDefinition {
            id: "clear".to_string(),
            name: "Clear".to_string(),
            weather_type: WeatherType::Clear,
            particle_texture: None,
            particle_count: Some(0),
            fall_speed: Some(0.0),
            spawn_radius: Some(0.0),
        });
        registry.weather_types.push(WeatherDefinition {
            id: "rain".to_string(),
            name: "Rain".to_string(),
            weather_type: WeatherType::Rain,
            particle_texture: Some("rain.png".to_string()),
            particle_count: Some(500),
            fall_speed: Some(25.0),
            spawn_radius: Some(30.0),
        });
        registry.weather_types.push(WeatherDefinition {
            id: "snow".to_string(),
            name: "Snow".to_string(),
            weather_type: WeatherType::Snow,
            particle_texture: Some("snow.png".to_string()),
            particle_count: Some(350),
            fall_speed: Some(5.0),
            spawn_radius: Some(30.0),
        });
    }

    commands.spawn((
        WeatherParticleSystem {
            weather_type: WeatherType::Clear,
            fall_speed: 0.0,
            spawn_radius: 30.0,
        },
        Transform::default(),
        Visibility::default(),
    ));
}

fn toggle_weather_system(
    keyboard_input: Res<ButtonInput<KeyCode>>,
    mut registry: ResMut<WeatherRegistry>,
    mut commands: Commands,
    particle_sys_query: Query<(Entity, &WeatherParticleSystem)>,
    particle_entities: Query<Entity, With<WeatherParticle>>,
    player_query: Query<&Transform, With<Player>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
) {
    if keyboard_input.just_pressed(KeyCode::KeyP) {
        if registry.weather_types.is_empty() {
            return;
        }

        registry.active_weather_index = (registry.active_weather_index + 1) % registry.weather_types.len();
        let current_def = &registry.weather_types[registry.active_weather_index];

        println!("[Weather System] Switched weather to: {}", current_def.name);

        for entity in particle_entities.iter() {
            commands.entity(entity).despawn();
        }

        let Ok(player_transform) = player_query.get_single() else { return; };
        let player_pos = player_transform.translation;

        let count = current_def.particle_count.unwrap_or(300);
        let radius = current_def.spawn_radius.unwrap_or(30.0);
        let speed = current_def.fall_speed.unwrap_or(15.0);

        if current_def.weather_type != WeatherType::Clear && count > 0 {
            let texture_path = current_def
                .particle_texture
                .as_deref()
                .unwrap_or("rain.png");
            
            let full_texture_path = format!("games://craft_and_ruin/mods/core/textures/{}", texture_path);

            let particle_mat = materials.add(StandardMaterial {
                base_color_texture: Some(asset_server.load(full_texture_path)),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                cull_mode: None,
                ..default()
            });

            let particle_mesh = meshes.add(create_billboard_quad());

            let mut rng = rand::thread_rng();

            for _ in 0..count {
                let rx = rng.gen_range(-radius..radius);
                let ry = rng.gen_range(0.0..25.0);
                let rz = rng.gen_range(-radius..radius);

                let spawn_pos = player_pos + Vec3::new(rx, ry, rz);

                let mut vel = Vec3::new(0.0, -speed, 0.0);
                if current_def.weather_type == WeatherType::Snow {
                    vel.x += rng.gen_range(-1.0..1.0);
                    vel.z += rng.gen_range(-1.0..1.0);
                }

                commands.spawn((
                    WeatherParticle { velocity: vel },
                    Mesh3d(particle_mesh.clone()),
                    MeshMaterial3d(particle_mat.clone()),
                    Transform::from_translation(spawn_pos),
                ));
            }
        }

        if let Ok((sys_entity, _)) = particle_sys_query.get_single() {
            commands.entity(sys_entity).insert(WeatherParticleSystem {
                weather_type: current_def.weather_type.clone(),
                fall_speed: speed,
                spawn_radius: radius,
            });
        }
    }
}

fn update_weather_particles_system(
    time: Res<Time>,
    player_query: Query<&Transform, With<Player>>,
    sys_query: Query<&WeatherParticleSystem>,
    mut particles: Query<(&mut Transform, &WeatherParticle), Without<Player>>,
) {
    let Ok(sys) = sys_query.get_single() else { return; };
    if sys.weather_type == WeatherType::Clear {
        return;
    }

    let Ok(player_transform) = player_query.get_single() else { return; };
    let player_pos = player_transform.translation;
    let delta = time.delta_secs();

    let mut rng = rand::thread_rng();

    for (mut transform, particle) in particles.iter_mut() {
        transform.translation += particle.velocity * delta;

        if transform.translation.y < player_pos.y - 5.0 {
            let rx = rng.gen_range(-sys.spawn_radius..sys.spawn_radius);
            let rz = rng.gen_range(-sys.spawn_radius..sys.spawn_radius);

            transform.translation = Vec3::new(
                player_pos.x + rx,
                player_pos.y + 20.0,
                player_pos.z + rz,
            );
        }
    }
}

fn recenter_weather_system(
    player_query: Query<&Transform, With<Player>>,
    sys_query: Query<&WeatherParticleSystem>,
    mut particles: Query<&mut Transform, (With<WeatherParticle>, Without<Player>)>,
) {
    let Ok(sys) = sys_query.get_single() else { return; };
    if sys.weather_type == WeatherType::Clear {
        return;
    }

    let Ok(player_transform) = player_query.get_single() else { return; };
    let player_pos = player_transform.translation;

    let mut rng = rand::thread_rng();

    for mut transform in particles.iter_mut() {
        let dist_x = (transform.translation.x - player_pos.x).abs();
        let dist_z = (transform.translation.z - player_pos.z).abs();

        if dist_x > sys.spawn_radius || dist_z > sys.spawn_radius {
            let rx = rng.gen_range(-sys.spawn_radius..sys.spawn_radius);
            let rz = rng.gen_range(-sys.spawn_radius..sys.spawn_radius);

            transform.translation = Vec3::new(
                player_pos.x + rx,
                player_pos.y + rng.gen_range(0.0..20.0),
                player_pos.z + rz,
            );
        }
    }
}

fn create_billboard_quad() -> Mesh {
    let mut builder = QuadMeshBuilder::default();
    let size = 0.4;

    let v0 = [-size, -size, 0.0];
    let v1 = [size, -size, 0.0];
    let v2 = [size, size, 0.0];
    let v3 = [-size, size, 0.0];

    let dir_to_center = Vec3::Z;
    let full_white = [1.0, 1.0, 1.0, 1.0];

    builder.add_quad([v0, v1, v2, v3], dir_to_center.to_array(), full_white);

    builder.build()
}