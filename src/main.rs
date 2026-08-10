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
use weather_mod::WeatherModPlugin;
use bevy::{
    asset::io::file::FileAssetReader,
    asset::io::AssetSource,
    log::LogPlugin,
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
    render::{
        settings::{Backends, WgpuSettings},
        RenderPlugin,
    },
};
use rand::Rng;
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

#[derive(Deserialize)]
pub struct BiomesConfigFile {
    pub biomes: Vec<BiomeDefinition>,
}

#[derive(Resource, Debug, Clone, Serialize, Deserialize)]
pub struct AtmosphereConfig {
    pub day_sky_color: [f32; 3],
    pub night_sky_color: [f32; 3],
    pub star_color: [f32; 3],
    pub fog_start: f32,
    pub fog_end: f32,
}

impl Default for AtmosphereConfig {
    fn default() -> Self {
        Self {
            day_sky_color: [0.46, 0.66, 0.96],    // Vibrant Minecraft blue
            night_sky_color: [0.03, 0.04, 0.08],  // Readable deep night sky
            star_color: [1.0, 1.0, 1.0],
            fog_start: 120.0,
            fog_end: 220.0,
        }
    }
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

#[derive(Resource)]
pub struct DayNightCycle {
    pub time: f32, // 0.0 = Noon, 0.5 = Sunset, 0.75 = Midnight
    pub speed: f32,
}

impl Default for DayNightCycle {
    fn default() -> Self {
        Self {
            time: 0.0,
            speed: 0.005,
        }
    }
}

#[derive(Component)]
pub struct SunLight;

#[derive(Component)]
pub struct Starfield;

#[derive(Component)]
pub struct StarMaterialMarker;

#[derive(Component)]
pub struct WaterMeshEntity;

#[derive(Component)]
pub struct CloudLayer;

#[derive(Component)]
pub struct CloudMaterialMarker;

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

    pub fn load_atmosphere_config(&self) -> AtmosphereConfig {
        let mods_dir = self.root_path.join("mods");
        if mods_dir.exists() {
            if let Ok(entries) = fs::read_dir(&mods_dir) {
                for entry in entries.flatten() {
                    let mod_path = entry.path();
                    if mod_path.is_dir() {
                        let atmos_file = mod_path.join("atmosphere.json");
                        if atmos_file.exists() {
                            if let Ok(content) = fs::read_to_string(&atmos_file) {
                                if let Ok(config) = serde_json::from_str::<AtmosphereConfig>(&content) {
                                    println!(
                                        "[Atmosphere Loader] Loaded custom atmosphere from mod: {:?}",
                                        entry.file_name()
                                    );
                                    return config;
                                }
                            }
                        }
                    }
                }
            }
        }
        println!("[Atmosphere Loader] No mod atmosphere.json found. Using fallback defaults.");
        AtmosphereConfig::default()
    }

    pub fn load_all_blocks(&self) -> (HashMap<String, BlockDefinition>, SunSettings) {
        let mut combined_blocks = HashMap::new();
        let mut sun_settings = SunSettings {
            position: [8.0, 100.0, 8.0],
            brightness: 12000.0,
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
        } else if let Ok(content) = fs::read_to_string("assets/blocks.json") {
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

    pub fn load_all_biomes(&self) -> Vec<BiomeDefinition> {
        let mut biomes = Vec::new();
        let mods_dir = self.root_path.join("mods");

        if mods_dir.exists() {
            if let Ok(entries) = fs::read_dir(&mods_dir) {
                for entry in entries.flatten() {
                    let mod_path = entry.path();
                    if mod_path.is_dir() {
                        let biome_file = mod_path.join("biomes.json");
                        if biome_file.exists() {
                            if let Ok(content) = fs::read_to_string(&biome_file) {
                                if let Ok(config) = serde_json::from_str::<BiomesConfigFile>(&content) {
                                    println!(
                                        "[Biome Loader] Loaded {} biomes from mod: {:?}",
                                        config.biomes.len(),
                                        entry.file_name()
                                    );
                                    biomes.extend(config.biomes);
                                }
                            }
                        }
                    }
                }
            }
        }

        if biomes.is_empty() {
            biomes.push(BiomeDefinition {
                name: "Plains".to_string(),
                temperature: 0.5,
                humidity: 0.5,
                top_block: "grass".to_string(),
                height_variation: 16.0,
            });
        }

        biomes
    }
}

fn main() {
    App::new()
        .register_asset_source(
            "games",
            AssetSource::build().with_reader(|| {
                Box::new(FileAssetReader::new("games"))
            }),
        )
        .init_resource::<DayNightCycle>()
        .insert_resource(ClearColor(Color::srgb(0.46, 0.66, 0.96)))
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
        .add_systems(Startup, (setup, spawn_clouds, spawn_starfield))
        .add_systems(
            Update,
            (
                day_night_cycle_system,
                grass_tick_system,
                incremental_chunk_mesh_system,
                move_clouds_system,
                animate_water_uvs_system,
                chunk_io_receiver_system,
                chunk_stream_system,
            ),
        )
        .run();
}

fn setup(mut commands: Commands) {
    let game = ActiveGame::new("craft_and_ruin");
    let atmos_config = game.load_atmosphere_config();

    commands.insert_resource(AmbientLight {
        color: Color::srgb(0.70, 0.82, 1.0),
        brightness: 800.0,
    });

    commands.spawn((
        SunLight,
        DirectionalLight {
            color: Color::srgb(1.0, 0.97, 0.88),
            illuminance: 12000.0,
            shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(60.0, 140.0, 40.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    let (block_map, _) = game.load_all_blocks();
    let loaded_structures = game.load_all_structures();
    let loaded_biomes = game.load_all_biomes();

    commands.insert_resource(atmos_config);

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
        biomes: loaded_biomes,
        modified_chunks,
        ..default()
    };

    commands.insert_resource(world);
}

fn day_night_cycle_system(
    time: Res<Time>,
    atmos: Res<AtmosphereConfig>,
    mut cycle: ResMut<DayNightCycle>,
    mut clear_color: ResMut<ClearColor>,
    mut ambient_light: ResMut<AmbientLight>,
    mut sun_query: Query<(&mut Transform, &mut DirectionalLight), (With<SunLight>, Without<Player>)>,
    mut fog_query: Query<&mut DistanceFog, With<Camera3d>>,
    star_query: Query<
        (&MeshMaterial3d<StandardMaterial>, &Transform),
        (With<StarMaterialMarker>, Without<SunLight>, Without<Player>, Without<CloudMaterialMarker>),
    >,
    cloud_query: Query<
        &MeshMaterial3d<StandardMaterial>,
        (With<CloudMaterialMarker>, Without<SunLight>, Without<Player>, Without<StarMaterialMarker>),
    >,
    player_query: Query<&Transform, (With<Player>, Without<SunLight>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    cycle.time = (cycle.time + time.delta_secs() * cycle.speed) % 1.0;

    let sun_angle = cycle.time * std::f32::consts::TAU;
    let sun_height = sun_angle.cos();

    // Daylight smooth intensity (1.0 = Noon, 0.0 = Night)
    let daylight = (sun_height * 2.0).clamp(0.0, 1.0);

    // Dynamic sky color transition
    let day_sky = Vec3::from_slice(&atmos.day_sky_color);
    let night_sky = Vec3::from_slice(&atmos.night_sky_color);
    let current_sky_vec = Vec3::lerp(night_sky, day_sky, daylight);
    let current_sky_color = Color::srgb(current_sky_vec.x, current_sky_vec.y, current_sky_vec.z);

    clear_color.0 = current_sky_color;

    // Rotate Sun and fade sun light
    if let Ok((mut sun_transform, mut sun_light)) = sun_query.get_single_mut() {
        let radius = 150.0;
        let sun_x = sun_angle.sin() * radius;
        let sun_y = sun_angle.cos() * radius;
        sun_transform.translation = Vec3::new(sun_x, sun_y, 40.0);
        sun_transform.look_at(Vec3::ZERO, Vec3::Y);

        sun_light.illuminance = 12000.0 * daylight;
    }

    // Baseline ambient light raised to 120.0 so night is readable
    ambient_light.brightness = 120.0 + (680.0 * daylight);
    ambient_light.color = Color::srgb(
        0.25 + (0.45 * daylight),
        0.28 + (0.52 * daylight),
        0.40 + (0.60 * daylight),
    );

    // Distance fog fades dark alongside the sky
    for mut fog in fog_query.iter_mut() {
        fog.color = current_sky_color;
        fog.falloff = FogFalloff::Linear {
            start: atmos.fog_start,
            end: atmos.fog_end,
        };
    }

    // Clouds darken dynamically as night falls
    if let Ok(cloud_mat_handle) = cloud_query.get_single() {
        if let Some(mat) = materials.get_mut(&cloud_mat_handle.0) {
            let cloud_brightness = 0.18 + (0.82 * daylight);
            mat.base_color = Color::srgb(
                cloud_brightness,
                cloud_brightness * 0.98,
                cloud_brightness * 1.05,
            );
        }
    }

    // Starfield Visibility
    if let Ok(_player_transform) = player_query.get_single() {
        if let Ok((star_mat_handle, _)) = star_query.get_single() {
            if let Some(mat) = materials.get_mut(&star_mat_handle.0) {
                let star_alpha = (1.0 - (daylight * 5.0)).clamp(0.0, 1.0);
                mat.base_color = Color::srgba(
                    atmos.star_color[0],
                    atmos.star_color[1],
                    atmos.star_color[2],
                    star_alpha,
                );
            }
        }
    }
}

fn spawn_starfield(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let star_count = 800;
    let mut builder = QuadMeshBuilder::default();
    let mut rng = rand::thread_rng();

    for _ in 0..star_count {
        let theta = rng.gen_range(0.0..std::f32::consts::TAU);
        let phi = rng.gen_range(0.1..std::f32::consts::FRAC_PI_2);
        let dist = 180.0;

        let x = dist * phi.sin() * theta.cos();
        let y = dist * phi.cos();
        let z = dist * phi.sin() * theta.sin();

        let star_pos = Vec3::new(x, y, z);
        let size = rng.gen_range(0.08..0.22); // Fine point stars

        let quad = [
            [star_pos.x - size, star_pos.y + size, star_pos.z],
            [star_pos.x + size, star_pos.y + size, star_pos.z],
            [star_pos.x + size, star_pos.y - size, star_pos.z],
            [star_pos.x - size, star_pos.y - size, star_pos.z],
        ];

        let normal = -star_pos.normalize();
        builder.add_quad(quad, normal.to_array(), [1.0, 1.0, 1.0, 1.0]);
    }

    let star_material = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 1.0, 0.0),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        ..default()
    });

    commands.spawn((
        Starfield,
        StarMaterialMarker,
        Mesh3d(meshes.add(builder.build())),
        MeshMaterial3d(star_material),
        Transform::default(),
    ));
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

            let white = [1.0, 1.0, 1.0, 1.0];

            // Top Face
            cloud_builder.add_quad(
                [[min_x, max_y, max_z], [max_x, max_y, max_z], [max_x, max_y, min_z], [min_x, max_y, min_z]],
                [0.0, 1.0, 0.0],
                white,
            );

            // Bottom Face
            cloud_builder.add_quad(
                [[min_x, min_y, min_z], [max_x, min_y, min_z], [max_x, min_y, max_z], [min_x, min_y, max_z]],
                [0.0, -1.0, 0.0],
                white,
            );

            // Side Faces
            if cx + 1 >= CLOUD_GRID_SIZE || !cloud_grid[cx + 1][cz] {
                cloud_builder.add_quad(
                    [[max_x, min_y, max_z], [max_x, min_y, min_z], [max_x, max_y, min_z], [max_x, max_y, max_z]],
                    [1.0, 0.0, 0.0],
                    white,
                );
            }

            if cx == 0 || !cloud_grid[cx - 1][cz] {
                cloud_builder.add_quad(
                    [[min_x, min_y, min_z], [min_x, min_y, max_z], [min_x, max_y, max_z], [min_x, max_y, min_z]],
                    [-1.0, 0.0, 0.0],
                    white,
                );
            }

            if cz + 1 >= CLOUD_GRID_SIZE || !cloud_grid[cx][cz + 1] {
                cloud_builder.add_quad(
                    [[min_x, min_y, max_z], [max_x, min_y, max_z], [max_x, max_y, max_z], [min_x, max_y, max_z]],
                    [0.0, 0.0, 1.0],
                    white,
                );
            }

            if cz == 0 || !cloud_grid[cx][cz - 1] {
                cloud_builder.add_quad(
                    [[max_x, min_y, min_z], [min_x, min_y, min_z], [min_x, max_y, min_z], [max_x, max_y, min_z]],
                    [0.0, 0.0, -1.0],
                    white,
                );
            }
        }
    }

    let cloud_material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        alpha_mode: AlphaMode::Opaque,
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        ..default()
    });

    commands.spawn((
        CloudLayer,
        CloudMaterialMarker,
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