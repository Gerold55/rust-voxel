mod block;
mod player;
mod ui;
mod chunk_saving;
mod model_loader;
mod weather_mod;

use block::{
    fbm_noise, grass_tick_system, incremental_chunk_mesh_system, BlockDefinition,
    ChunkMeshEntity, ChunkPos, ChunkWorld, ConfigFile, QuadMeshBuilder, StructureConfigFile,
    StructureDefinition, SunSettings,
};
use player::Player;
use model_loader::ModelLoaderPlugin;
use weather_mod::WeatherModPlugin; // Cleaned up import
use bevy::{
    log::LogPlugin,
    prelude::*,
    render::{
        settings::{Backends, WgpuSettings},
        RenderPlugin,
    },
};
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, fs, path::PathBuf};

const CLOUD_HEIGHT: f32 = 140.0;
const CLOUD_GRID_SIZE: usize = 64;
const CLOUD_BLOCK_SIZE: f32 = 6.0;
const CLOUD_THICKNESS: f32 = 4.0;
const CLOUD_SPEED: f32 = 2.5;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TerrainSettings {
    pub base_height: usize,
    pub height_variation: f32,
    pub noise_scale: f32,
    pub top_block: String,
    pub dirt_block: String,
    pub dirt_depth: usize,
    pub stone_block: String,
    pub bedrock_block: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BiomeDefinition {
    pub name: String,
    pub temperature: f32,
    pub humidity: f32,
    pub top_block: String,
    pub height_variation: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomBlockPlacement {
    pub x: usize,
    pub y: usize,
    pub z: usize,
    pub block_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkConfig {
    pub generator: String,
    pub terrain_settings: TerrainSettings,
    pub biomes: Option<Vec<BiomeDefinition>>,
    pub custom_blocks: Option<Vec<CustomBlockPlacement>>,
}

#[derive(Resource)]
pub struct WaterAnimation {
    pub timer: Timer,
    pub current_frame: usize,
    pub total_frames: usize,
}

#[derive(Component)]
pub struct WaterMeshEntity;

#[derive(Component)]
pub struct CloudLayer;

pub struct ActiveGame {
    pub name: String,
    pub root_path: PathBuf,
}

impl ActiveGame {
    pub fn new(game_id: &str) -> Self {
        let root_path = PathBuf::from("games").join(game_id);
        Self {
            name: game_id.to_string(),
            root_path,
        }
    }

    pub fn load_all_blocks(&self) -> (HashMap<String, BlockDefinition>, SunSettings) {
        let mut combined_blocks = HashMap::new();
        let mut sun_settings = SunSettings {
            position: [8.0, 100.0, 8.0],
            brightness: 10000.0,
            size: 10.0,
            texture: "sun.png".to_string(),
        };

        let mods_dir = self.root_path.join("mods");

        if mods_dir.exists() {
            if let Ok(entries) = fs::read_dir(&mods_dir) {
                for entry in entries.flatten() {
                    let mod_path = entry.path();
                    if mod_path.is_dir() {
                        let blocks_file = mod_path.join("blocks.json");
                        if blocks_file.exists() {
                            if let Ok(content) = fs::read_to_string(&blocks_file) {
                                if let Ok(config) = serde_json::from_str::<ConfigFile>(&content) {
                                    if let Some(blocks) = config.blocks {
                                        for def in blocks {
                                            combined_blocks.insert(def.id.clone(), def);
                                        }
                                    }
                                    if let Some(sun) = config.sun_settings {
                                        sun_settings = sun;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        } else {
            if let Ok(content) = fs::read_to_string("assets/blocks.json") {
                if let Ok(config) = serde_json::from_str::<ConfigFile>(&content) {
                    if let Some(blocks) = config.blocks {
                        for def in blocks {
                            combined_blocks.insert(def.id.clone(), def);
                        }
                    }
                    if let Some(sun) = config.sun_settings {
                        sun_settings = sun;
                    }
                }
            }
        }

        (combined_blocks, sun_settings)
    }

    pub fn load_all_structures(&self) -> Vec<StructureDefinition> {
        let mut structures = Vec::new();
        let mods_dir = self.root_path.join("mods");

        if mods_dir.exists() {
            if let Ok(entries) = fs::read_dir(&mods_dir) {
                for entry in entries.flatten() {
                    let struct_file = entry.path().join("structures.json");
                    if struct_file.exists() {
                        if let Ok(content) = fs::read_to_string(&struct_file) {
                            if let Ok(parsed) = serde_json::from_str::<StructureConfigFile>(&content) {
                                structures.extend(parsed.structures);
                            }
                        }
                    }
                }
            }
        }
        structures
    }
}

fn main() {
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.45, 0.70, 1.0)))
        .insert_resource(WaterAnimation {
            timer: Timer::from_seconds(0.12, TimerMode::Repeating),
            current_frame: 0,
            total_frames: 16,
        })
        .add_plugins((
            DefaultPlugins
                .set(ImagePlugin::default_nearest())
                .set(LogPlugin {
                    filter: "info,wgpu_core=warn,wgpu_hal=warn,rust_voxel=debug".into(),
                    level: bevy::log::Level::DEBUG,
                    ..default()
                })
                .set(RenderPlugin {
                    render_creation: bevy::render::settings::RenderCreation::Automatic(
                        WgpuSettings {
                            backends: Some(Backends::DX12 | Backends::VULKAN),
                            ..default()
                        },
                    ),
                    ..default()
                }),
            player::PlayerPlugin,
            ui::UiPlugin,
            ModelLoaderPlugin,
            WeatherModPlugin,
        ))
        .add_systems(Startup, (setup, spawn_clouds))
        .add_systems(
            Update,
            (
                (grass_tick_system, incremental_chunk_mesh_system, move_clouds_system),
                (animate_water_uvs_system, chunk_io_receiver_system, chunk_stream_system),
            ),
        )
        .run();
}

fn setup(
    mut commands: Commands,
) {
    commands.insert_resource(AmbientLight {
        color: Color::WHITE,
        brightness: 1200.0,
    });

    let game = ActiveGame::new("craft_and_ruin");
    let (block_map, _) = game.load_all_blocks();
    let loaded_structures = game.load_all_structures();

    let world_io = chunk_saving::WorldIoSystem::new();
    commands.insert_resource(world_io);

    let mut chunks = HashMap::new();
    let mut modified_chunks = HashSet::new();

    let initial_radius = 4;
    for dx in -initial_radius..=initial_radius {
        for dz in -initial_radius..=initial_radius {
            let c_pos = ChunkPos { x: dx, z: dz };
            let voxels = chunk_saving::load_chunk_from_disk_or_gen_sync(c_pos, &loaded_structures);
            chunks.insert(c_pos, voxels);
            modified_chunks.insert(c_pos);
        }
    }

    let world = ChunkWorld {
        chunks,
        block_map,
        structures: loaded_structures,
        modified_chunks,
        ..default()
    };

    commands.insert_resource(world);
}

fn chunk_io_receiver_system(
    mut world_io: ResMut<chunk_saving::WorldIoSystem>,
    mut world: ResMut<ChunkWorld>,
) {
    while let Ok(chunk_saving::DiskTaskResponse::Loaded(pos, voxels)) = world_io.response_rx.try_recv() {
        world_io.inflight_chunks.remove(&pos);
        world.chunks.insert(pos, voxels);
        world.modified_chunks.insert(pos);
    }
}

fn chunk_stream_system(
    mut commands: Commands,
    player_query: Query<&Transform, With<Player>>,
    mut world_io: ResMut<chunk_saving::WorldIoSystem>,
    mut world: ResMut<ChunkWorld>,
    mesh_entities: Query<(Entity, &ChunkMeshEntity)>,
) {
    let Ok(player_transform) = player_query.get_single() else { return; };

    let player_chunk_x = (player_transform.translation.x / 16.0).floor() as i32;
    let player_chunk_z = (player_transform.translation.z / 16.0).floor() as i32;

    let render_distance: i32 = 8;
    let render_dist_sq = render_distance * render_distance;

    for dx in -render_distance..=render_distance {
        for dz in -render_distance..=render_distance {
            if dx * dx + dz * dz > render_dist_sq {
                continue;
            }

            let target_pos = ChunkPos {
                x: player_chunk_x + dx,
                z: player_chunk_z + dz,
            };

            if !world.chunks.contains_key(&target_pos) && !world_io.inflight_chunks.contains(&target_pos) {
                world_io.inflight_chunks.insert(target_pos);
                let _ = world_io.request_tx.send(chunk_saving::DiskTaskRequest::Load(target_pos));
            }
        }
    }

    let unload_distance = render_distance + 2;
    let mut chunks_to_remove = Vec::new();

    for pos in world.chunks.keys() {
        let dx = (pos.x - player_chunk_x).abs();
        let dz = (pos.z - player_chunk_z).abs();

        if dx > unload_distance || dz > unload_distance {
            chunks_to_remove.push(*pos);
        }
    }

    for pos in chunks_to_remove {
        if let Some(voxels) = world.chunks.remove(&pos) {
            if world.modified_chunks.contains(&pos) {
                let _ = world_io.request_tx.send(chunk_saving::DiskTaskRequest::Save(pos, voxels));
                world.modified_chunks.remove(&pos);
            }

            for (entity, mesh_entity) in mesh_entities.iter() {
                if mesh_entity.pos == pos {
                    commands.entity(entity).despawn();
                }
            }
        }
    }
}

fn spawn_clouds(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut cloud_grid = vec![vec![false; CLOUD_GRID_SIZE]; CLOUD_GRID_SIZE];

    for cx in 0..CLOUD_GRID_SIZE {
        for cz in 0..CLOUD_GRID_SIZE {
            let sample_x = cx as f32 * 0.08;
            let sample_z = cz as f32 * 0.08;
            if fbm_noise(sample_x, sample_z) > 0.46 {
                cloud_grid[cx][cz] = true;
            }
        }
    }

    let mut cloud_builder = QuadMeshBuilder::default();
    let total_width = CLOUD_GRID_SIZE as f32 * CLOUD_BLOCK_SIZE;
    let offset = total_width / 2.0;

    for cx in 0..CLOUD_GRID_SIZE {
        for cz in 0..CLOUD_GRID_SIZE {
            if !cloud_grid[cx][cz] {
                continue;
            }

            let min_x = (cx as f32 * CLOUD_BLOCK_SIZE) - offset;
            let max_x = min_x + CLOUD_BLOCK_SIZE;
            let min_z = (cz as f32 * CLOUD_BLOCK_SIZE) - offset;
            let max_z = min_z + CLOUD_BLOCK_SIZE;

            let min_y = CLOUD_HEIGHT;
            let max_y = CLOUD_HEIGHT + CLOUD_THICKNESS;

            cloud_builder.add_quad(
                [[min_x, max_y, max_z], [max_x, max_y, max_z], [max_x, max_y, min_z], [min_x, max_y, min_z]],
                [0.0, 1.0, 0.0],
            );
            cloud_builder.add_quad(
                [[min_x, min_y, min_z], [max_x, min_y, min_z], [max_x, min_y, max_z], [min_x, min_y, max_z]],
                [0.0, -1.0, 0.0],
            );

            if cx + 1 >= CLOUD_GRID_SIZE || !cloud_grid[cx + 1][cz] {
                cloud_builder.add_quad(
                    [[max_x, min_y, max_z], [max_x, min_y, min_z], [max_x, max_y, min_z], [max_x, max_y, max_z]],
                    [1.0, 0.0, 0.0],
                );
            }

            if cx == 0 || !cloud_grid[cx - 1][cz] {
                cloud_builder.add_quad(
                    [[min_x, min_y, min_z], [min_x, min_y, max_z], [min_x, max_y, max_z], [min_x, max_y, min_z]],
                    [-1.0, 0.0, 0.0],
                );
            }

            if cz + 1 >= CLOUD_GRID_SIZE || !cloud_grid[cx][cz + 1] {
                cloud_builder.add_quad(
                    [[min_x, min_y, max_z], [max_x, min_y, max_z], [max_x, max_y, max_z], [max_x, max_y, max_z]],
                    [0.0, 0.0, 1.0],
                );
            }

            if cz == 0 || !cloud_grid[cx][cz - 1] {
                cloud_builder.add_quad(
                    [[max_x, min_y, min_z], [min_x, min_y, min_z], [min_x, max_y, min_z], [max_x, max_y, min_z]],
                    [0.0, 0.0, -1.0],
                );
            }
        }
    }

    let cloud_material = materials.add(StandardMaterial {
        base_color: Color::srgb(2.5, 2.5, 2.5),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        fog_enabled: false,
        ..default()
    });

    commands.spawn((
        CloudLayer,
        Mesh3d(meshes.add(cloud_builder.build())),
        MeshMaterial3d(cloud_material),
        Transform::from_xyz(0.0, 0.0, 0.0),
    ));
}

fn move_clouds_system(time: Res<Time>, mut query: Query<&mut Transform, With<CloudLayer>>) {
    let delta = time.delta_secs();
    let loop_limit = (CLOUD_GRID_SIZE as f32 * CLOUD_BLOCK_SIZE) / 2.0;

    for mut transform in query.iter_mut() {
        transform.translation.x += CLOUD_SPEED * delta;

        if transform.translation.x > loop_limit {
            transform.translation.x -= loop_limit * 2.0;
        }
    }
}

fn animate_water_uvs_system(
    time: Res<Time>,
    mut anim: ResMut<WaterAnimation>,
    mut meshes: ResMut<Assets<Mesh>>,
    query: Query<&Mesh3d, With<WaterMeshEntity>>,
) {
    anim.timer.tick(time.delta());
    if !anim.timer.just_finished() {
        return;
    }

    anim.current_frame = (anim.current_frame + 1) % anim.total_frames;
    let frame_height = 1.0 / anim.total_frames as f32;
    let v_offset = anim.current_frame as f32 * frame_height;

    for mesh_handle in query.iter() {
        if let Some(mesh) = meshes.get_mut(&mesh_handle.0) {
            if let Some(bevy::render::mesh::VertexAttributeValues::Float32x2(uvs)) = 
                mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0) 
            {
                let count = uvs.len() / 4;
                for i in 0..count {
                    let base_idx = i * 4;
                    for v_idx in 0..4 {
                        let original_v = match v_idx {
                            0 | 1 => 1.0,
                            _ => 0.0,
                        };
                        let scaled_v = original_v * frame_height + v_offset;
                        uvs[base_idx + v_idx][1] = scaled_v;
                    }
                }
            }
        }
    }
}