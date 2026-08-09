use bevy::prelude::*;
use serde::Deserialize;
use std::{collections::HashMap, fs, path::PathBuf};

pub struct ParticleEnginePlugin;

impl Plugin for ParticleEnginePlugin {
    fn build(&self, app: &mut App) {
        let registry = ParticleRegistry::load("craft_and_ruin");

        app.insert_resource(registry)
            .add_systems(Update, (particle_spawner_system, particle_update_system));
    }
}

#[derive(Deserialize, Debug, Clone)]
pub struct ParticleEffectDef {
    pub id: String,
    pub texture: String,
    pub spawn_rate_per_sec: u32,
    pub lifetime_seconds: f32,
    pub size: [f32; 2],
    pub velocity_min: [f32; 3],
    pub velocity_max: [f32; 3],
    pub spawn_radius: f32,
    pub color: [f32; 4],
}

#[derive(Resource, Default)]
pub struct ParticleRegistry {
    pub effects: HashMap<String, ParticleEffectDef>,
}

impl ParticleRegistry {
    pub fn load(game_id: &str) -> Self {
        let mut effects = HashMap::new();
        let mods_dir = PathBuf::from("games").join(game_id).join("mods");

        if mods_dir.exists() {
            if let Ok(entries) = fs::read_dir(&mods_dir) {
                for entry in entries.flatten() {
                    let particle_file = entry.path().join("particles.json");
                    if particle_file.exists() {
                        if let Ok(content) = fs::read_to_string(&particle_file) {
                            #[derive(Deserialize)]
                            struct Wrapper {
                                particles: Vec<ParticleEffectDef>,
                            }
                            if let Ok(parsed) = serde_json::from_str::<Wrapper>(&content) {
                                for def in parsed.particles {
                                    effects.insert(def.id.clone(), def);
                                }
                            }
                        }
                    }
                }
            }
        }

        Self { effects }
    }
}

#[derive(Component)]
pub struct Particle {
    pub velocity: Vec3,
    pub lifetime_timer: Timer,
}

#[derive(Component)]
pub struct ParticleEmitter {
    pub effect_id: String,
    pub active: bool,
    pub spawn_timer: Timer,
}

fn particle_spawner_system(
    mut commands: Commands,
    time: Res<Time>,
    registry: Res<ParticleRegistry>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    player_query: Query<&Transform, With<crate::player::Player>>,
    mut emitters: Query<(&Transform, &mut ParticleEmitter)>,
) {
    let Ok(player_transform) = player_query.get_single() else { return; };

    for (emitter_transform, mut emitter) in emitters.iter_mut() {
        if !emitter.active {
            continue;
        }

        let Some(def) = registry.effects.get(&emitter.effect_id) else { continue; };

        emitter.spawn_timer.tick(time.delta());
        if emitter.spawn_timer.just_finished() {
            let mut rng = rand::thread_rng();

            // Calculate random offset relative to player camera/emitter
            let offset_x = (rand::random::<f32>() - 0.5) * 2.0 * def.spawn_radius;
            let offset_z = (rand::random::<f32>() - 0.5) * 2.0 * def.spawn_radius;
            let spawn_pos = player_transform.translation + Vec3::new(offset_x, 12.0, offset_z);

            // Interpolate velocity ranges
            let vx = def.velocity_min[0] + rand::random::<f32>() * (def.velocity_max[0] - def.velocity_min[0]);
            let vy = def.velocity_min[1] + rand::random::<f32>() * (def.velocity_max[1] - def.velocity_min[1]);
            let vz = def.velocity_min[2] + rand::random::<f32>() * (def.velocity_max[2] - def.velocity_min[2]);

            let mesh = Mesh::from(Rectangle::new(def.size[0], def.size[1]));
            let mat = materials.add(StandardMaterial {
                base_color_texture: Some(asset_server.load(&def.texture)),
                base_color: Color::srgba(def.color[0], def.color[1], def.color[2], def.color[3]),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                cull_mode: None,
                fog_enabled: false,
                ..default()
            });

            commands.spawn((
                Particle {
                    velocity: Vec3::new(vx, vy, vz),
                    lifetime_timer: Timer::from_seconds(def.lifetime_seconds, TimerMode::Once),
                },
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(mat),
                Transform::from_translation(spawn_pos),
            ));
        }
    }
}

fn particle_update_system(
    mut commands: Commands,
    time: Res<Time>,
    camera_query: Query<&Transform, With<Camera>>,
    mut particles: Query<(Entity, &mut Transform, &mut Particle), Without<Camera>>,
) {
    let delta = time.delta_secs();
    let Ok(cam_transform) = camera_query.get_single() else { return; };

    for (entity, mut transform, mut particle) in particles.iter_mut() {
        // Move particle along its velocity vector
        transform.translation += particle.velocity * delta;

        // Billboard effect: Face camera
        transform.rotation = cam_transform.rotation;

        // Despawn particle when lifetime expires
        particle.lifetime_timer.tick(time.delta());
        if particle.lifetime_timer.finished() {
            commands.entity(entity).despawn();
        }
    }
}