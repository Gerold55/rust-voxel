mod player;
mod ui;

use bevy::{
    log::LogPlugin,
    prelude::*,
    render::{
        mesh::{Indices, PrimitiveTopology},
        render_asset::RenderAssetUsages,
        settings::{Backends, WgpuSettings},
        RenderPlugin,
    },
};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs};

pub const CHUNK_X: usize = 16;
pub const CHUNK_Y: usize = 256;
pub const CHUNK_Z: usize = 16;

const CLOUD_HEIGHT: f32 = 140.0;
const CLOUD_GRID_SIZE: usize = 64;
const CLOUD_BLOCK_SIZE: f32 = 6.0;
const CLOUD_THICKNESS: f32 = 4.0;
const CLOUD_SPEED: f32 = 2.5;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SunSettings {
    pub texture: String,
    pub brightness: f32,
    pub size: f32,
    pub position: [f32; 3],
}

impl Default for SunSettings {
    fn default() -> Self {
        Self {
            texture: "textures/sun.png".to_string(),
            brightness: 10000.0,
            size: 80.0,
            position: [120.0, 180.0, 100.0],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockDefinition {
    pub id: String,
    pub name: String,
    pub is_solid: bool,
    pub top_texture: String,
    pub side_base_texture: String,
    pub side_overlay_texture: Option<String>,
    pub bottom_texture: String,
    pub color_tint: Option<[f32; 3]>,
    pub turns_into_when_covered: Option<String>,
    pub can_spread: Option<bool>,
    pub can_be_covered_by_spread: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigFile {
    pub sun_settings: Option<SunSettings>,
    pub blocks: Option<Vec<BlockDefinition>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}

#[derive(Resource)]
pub struct WaterAnimation {
    pub timer: Timer,
    pub current_frame: usize,
    pub total_frames: usize,
}

#[derive(Component)]
pub struct WaterMeshEntity;

#[derive(Resource)]
pub struct ChunkWorld {
    pub chunks: HashMap<ChunkPos, Vec<Vec<Vec<String>>>>,
    pub block_map: HashMap<String, BlockDefinition>,
    pub dirty: bool,
}

impl ChunkWorld {
    pub fn get_block(&self, world_x: i32, world_y: i32, world_z: i32) -> String {
        if world_y < 0 || world_y >= CHUNK_Y as i32 {
            return "air".to_string();
        }

        let chunk_x = if world_x < 0 { (world_x + 1) / CHUNK_X as i32 - 1 } else { world_x / CHUNK_X as i32 };
        let chunk_z = if world_z < 0 { (world_z + 1) / CHUNK_Z as i32 - 1 } else { world_z / CHUNK_Z as i32 };

        let local_x = world_x.rem_euclid(CHUNK_X as i32) as usize;
        let local_z = world_z.rem_euclid(CHUNK_Z as i32) as usize;

        if let Some(chunk) = self.chunks.get(&ChunkPos { x: chunk_x, z: chunk_z }) {
            return chunk[local_x][world_y as usize][local_z].clone();
        }

        "air".to_string()
    }

    pub fn set_block(&mut self, world_x: i32, world_y: i32, world_z: i32, block_id: String) {
        if world_y < 0 || world_y >= CHUNK_Y as i32 {
            return;
        }

        let chunk_x = if world_x < 0 { (world_x + 1) / CHUNK_X as i32 - 1 } else { world_x / CHUNK_X as i32 };
        let chunk_z = if world_z < 0 { (world_z + 1) / CHUNK_Z as i32 - 1 } else { world_z / CHUNK_Z as i32 };

        let local_x = world_x.rem_euclid(CHUNK_X as i32) as usize;
        let local_z = world_z.rem_euclid(CHUNK_Z as i32) as usize;

        let c_pos = ChunkPos { x: chunk_x, z: chunk_z };
        if let Some(chunk) = self.chunks.get_mut(&c_pos) {
            chunk[local_x][world_y as usize][local_z] = block_id;
            self.dirty = true;
        }
    }

    pub fn is_solid(&self, world_x: i32, world_y: i32, world_z: i32) -> bool {
        let block_id = self.get_block(world_x, world_y, world_z);
        if block_id == "air" {
            return false;
        }
        self.block_map.get(&block_id).map_or(false, |def| def.is_solid)
    }

    pub fn tick_random_blocks(&mut self, sample_count: usize) {
        let mut rng = rand::thread_rng();
        let mut changes = Vec::new();
        let chunk_keys: Vec<ChunkPos> = self.chunks.keys().cloned().collect();

        if chunk_keys.is_empty() {
            return;
        }

        for _ in 0..sample_count {
            let c_pos = chunk_keys[rng.gen_range(0..chunk_keys.len())];
            let x = rng.gen_range(0..CHUNK_X);
            let y = rng.gen_range(0..CHUNK_Y);
            let z = rng.gen_range(0..CHUNK_Z);

            let chunk = self.chunks.get(&c_pos).unwrap();
            let block_id = &chunk[x][y][z];
            if block_id == "air" {
                continue;
            }

            let world_x = c_pos.x * CHUNK_X as i32 + x as i32;
            let world_z = c_pos.z * CHUNK_Z as i32 + z as i32;

            if let Some(def) = self.block_map.get(block_id) {
                if let Some(ref target_id) = def.turns_into_when_covered {
                    if y < CHUNK_Y - 1 && self.get_block(world_x, (y + 1) as i32, world_z) != "air" {
                        if rng.gen_bool(0.33) {
                            changes.push((c_pos, x, y, z, target_id.clone()));
                            continue;
                        }
                    }
                }
            }
        }

        if !changes.is_empty() {
            for (c_pos, x, y, z, new_block) in changes {
                if let Some(chunk) = self.chunks.get_mut(&c_pos) {
                    chunk[x][y][z] = new_block;
                }
            }
            self.dirty = true;
        }
    }
}

#[derive(Component)]
pub struct ChunkMeshEntity;

#[derive(Component)]
pub struct CloudLayer;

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
        ))
        .add_systems(Startup, (setup, spawn_clouds))
        .add_systems(Update, (grass_tick_system, rebuild_chunk_mesh_system, move_clouds_system, animate_water_uvs_system))
        .run();
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
) {
    commands.insert_resource(AmbientLight {
        color: Color::WHITE,
        brightness: 1200.0,
    });

    let blocks_json = fs::read_to_string("assets/blocks.json").expect("Failed to read assets/blocks.json");
    let (block_defs, sun_config): (Vec<BlockDefinition>, SunSettings) = 
        if let Ok(config) = serde_json::from_str::<ConfigFile>(&blocks_json) {
            (config.blocks.unwrap_or_default(), config.sun_settings.unwrap_or_default())
        } else {
            let defs: Vec<BlockDefinition> = serde_json::from_str(&blocks_json).expect("Failed to parse blocks.json");
            (defs, SunSettings::default())
        };

    let block_map: HashMap<String, BlockDefinition> = block_defs.into_iter().map(|def| (def.id.clone(), def)).collect();

    let mapgen_json = fs::read_to_string("assets/mapgen.json").expect("Failed to read assets/mapgen.json");
    let config: ChunkConfig = serde_json::from_str(&mapgen_json).expect("Failed to parse mapgen.json");

    let mut chunks = HashMap::new();
    let settings = &config.terrain_settings;
    let biomes = config.biomes.unwrap_or_default();

    let chunk_offsets = [
        (0, 0), (1, 0), (2, 0), (3, 0),
        (0, 1), (1, 1), (2, 1), (3, 1),
    ];

    for &(cx, cz) in &chunk_offsets {
        let mut voxels = vec![vec![vec!["air".to_string(); CHUNK_Z]; CHUNK_Y]; CHUNK_X];

        for x in 0..CHUNK_X {
            for z in 0..CHUNK_Z {
                let world_x = (cx * CHUNK_X as i32) + x as i32;
                let world_z = (cz * CHUNK_Z as i32) + z as i32;

                let temp = simple_noise(world_x as f32 * 0.01, world_z as f32 * 0.01);
                let selected_biome = if biomes.is_empty() {
                    None
                } else {
                    let idx = ((temp.abs() * biomes.len() as f32) as usize) % biomes.len();
                    Some(&biomes[idx])
                };

                let top_block = selected_biome.map_or(settings.top_block.clone(), |b| b.top_block.clone());
                let variation = selected_biome.map_or(settings.height_variation, |b| b.height_variation);

                let height_offset = (fbm_noise(
                    world_x as f32 * settings.noise_scale,
                    world_z as f32 * settings.noise_scale,
                ) * variation) as usize;

                let surface_y = (settings.base_height + height_offset).min(CHUNK_Y - 1);

                for y in 0..=surface_y {
                    if y == 0 {
                        voxels[x][y][z] = settings.bedrock_block.clone();
                    } else if y < surface_y.saturating_sub(settings.dirt_depth) {
                        voxels[x][y][z] = settings.stone_block.clone();
                    } else if y < surface_y {
                        voxels[x][y][z] = settings.dirt_block.clone();
                    } else {
                        voxels[x][y][z] = top_block.clone();
                    }
                }
            }
        }

        if cx == 0 && cz == 0 {
            let center_x = CHUNK_X / 2;
            let center_z = CHUNK_Z / 2;
            let mut surface_y = settings.base_height;
            for y in (0..CHUNK_Y).rev() {
                if voxels[center_x][y][center_z] != "air" {
                    surface_y = y;
                    break;
                }
            }
            generate_tree(&mut voxels, center_x, surface_y + 1, center_z);
        }

        chunks.insert(ChunkPos { x: cx, z: cz }, voxels);
    }

    let world = ChunkWorld {
        chunks,
        block_map,
        dirty: false,
    };

    build_chunk_geometry(&mut commands, &mut meshes, &mut materials, &asset_server, &world);
    commands.insert_resource(world);

    let sun_pos = Vec3::from_slice(&sun_config.position);

    commands.spawn((
        DirectionalLight {
            shadows_enabled: true,
            illuminance: sun_config.brightness,
            ..default()
        },
        Transform::from_translation(sun_pos)
            .looking_at(Vec3::new(8.0, 64.0, 8.0), Vec3::Y),
    ));

    let sun_mesh = Mesh::from(Cuboid::new(sun_config.size, sun_config.size, 0.1));
    let sun_material = materials.add(StandardMaterial {
        base_color_texture: Some(asset_server.load(&sun_config.texture)),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    });

    commands.spawn((
        Mesh3d(meshes.add(sun_mesh)),
        MeshMaterial3d(sun_material),
        Transform::from_translation(sun_pos)
            .looking_at(Vec3::new(8.0, 64.0, 8.0), Vec3::Y),
    ));
}

fn generate_tree(voxels: &mut Vec<Vec<Vec<String>>>, start_x: usize, start_y: usize, start_z: usize) {
    let trunk_height = 6;
    
    for y_offset in 0..trunk_height {
        let y = start_y + y_offset;
        if y < CHUNK_Y {
            voxels[start_x][y][start_z] = "wood".to_string();
        }
    }

    let leaf_base_y = start_y + 3;
    let leaf_top_y = start_y + trunk_height + 1;

    for y in leaf_base_y..=leaf_top_y {
        if y >= CHUNK_Y { continue; }

        let radius = if y == leaf_top_y { 
            1 
        } else if y >= leaf_top_y - 1 { 
            2 
        } else { 
            2 
        };

        for x_off in -(radius as i32)..=(radius as i32) {
            for z_off in -(radius as i32)..=(radius as i32) {
                let nx = (start_x as i32 + x_off) as usize;
                let nz = (start_z as i32 + z_off) as usize;

                if nx < CHUNK_X && nz < CHUNK_Z {
                    if radius == 2 && y < leaf_top_y - 1 && x_off.abs() == 2 && z_off.abs() == 2 {
                        continue;
                    }

                    if voxels[nx][y][nz] == "air" {
                        voxels[nx][y][nz] = "oak_leaves".to_string();
                    }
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
                false, 
                0,
            );
            cloud_builder.add_quad(
                [[min_x, min_y, min_z], [max_x, min_y, min_z], [max_x, min_y, max_z], [min_x, min_y, max_z]],
                [0.0, -1.0, 0.0],
                false, 
                0,
            );

            if cx + 1 >= CLOUD_GRID_SIZE || !cloud_grid[cx + 1][cz] {
                cloud_builder.add_quad(
                    [[max_x, min_y, max_z], [max_x, min_y, min_z], [max_x, max_y, min_z], [max_x, max_y, max_z]],
                    [1.0, 0.0, 0.0],
                    false, 
                    0,
                );
            }

            if cx == 0 || !cloud_grid[cx - 1][cz] {
                cloud_builder.add_quad(
                    [[min_x, min_y, min_z], [min_x, min_y, max_z], [min_x, max_y, max_z], [min_x, max_y, min_z]],
                    [-1.0, 0.0, 0.0],
                    false, 
                    0,
                );
            }

            if cz + 1 >= CLOUD_GRID_SIZE || !cloud_grid[cx][cz + 1] {
                cloud_builder.add_quad(
                    [[min_x, min_y, max_z], [max_x, min_y, max_z], [max_x, max_y, max_z], [max_x, max_y, max_z]],
                    [0.0, 0.0, 1.0],
                    false, 
                    0,
                );
            }

            if cz == 0 || !cloud_grid[cx][cz - 1] {
                cloud_builder.add_quad(
                    [[max_x, min_y, min_z], [min_x, min_y, min_z], [min_x, max_y, min_z], [max_x, max_y, min_z]],
                    [0.0, 0.0, -1.0],
                    false, 
                    0,
                );
            }
        }
    }

    let cloud_material = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 1.0, 0.85),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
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

fn grass_tick_system(time: Res<Time>, mut timer: Local<f32>, mut world: ResMut<ChunkWorld>) {
    *timer += time.delta_secs();
    if *timer >= 1.5 {
        *timer = 0.0;
        world.tick_random_blocks(12);
    }
}

fn rebuild_chunk_mesh_system(
    mut commands: Commands,
    mut world: ResMut<ChunkWorld>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
    query: Query<Entity, With<ChunkMeshEntity>>,
) {
    if world.dirty {
        for entity in query.iter() {
            commands.entity(entity).despawn();
        }

        build_chunk_geometry(&mut commands, &mut meshes, &mut materials, &asset_server, &world);
        world.dirty = false;
    }
}

fn build_chunk_geometry(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    asset_server: &Res<AssetServer>,
    world: &ChunkWorld,
) {
    let mut base_mesh_builders: HashMap<String, QuadMeshBuilder> = HashMap::new();
    let mut top_mesh_builders: HashMap<String, QuadMeshBuilder> = HashMap::new();
    let mut overlay_mesh_builders: HashMap<String, QuadMeshBuilder> = HashMap::new();

    let mut water_mesh_builder = QuadMeshBuilder::default();

    for (&c_pos, voxels) in &world.chunks {
        let chunk_world_x = c_pos.x * CHUNK_X as i32;
        let chunk_world_z = c_pos.z * CHUNK_Z as i32;

        for x in 0..CHUNK_X {
            for y in 0..CHUNK_Y {
                for z in 0..CHUNK_Z {
                    let block_id = &voxels[x][y][z];
                    if block_id == "air" {
                        continue;
                    }

                    let def = match world.block_map.get(block_id) {
                        Some(d) => d,
                        None => continue,
                    };

                    let wx = chunk_world_x + x as i32;
                    let wy = y as i32;
                    let wz = chunk_world_z + z as i32;

                    let fx = wx as f32;
                    let fy = wy as f32;
                    let fz = wz as f32;

                    let faces = [
                        ((0, 1, 0), [[fx, fy + 1.0, fz], [fx, fy + 1.0, fz + 1.0], [fx + 1.0, fy + 1.0, fz + 1.0], [fx + 1.0, fy + 1.0, fz]], [0.0, 1.0, 0.0], 0),
                        ((0, -1, 0), [[fx, fy, fz + 1.0], [fx, fy, fz], [fx + 1.0, fy, fz], [fx + 1.0, fy, fz + 1.0]], [0.0, -1.0, 0.0], 1),
                        ((0, 0, 1), [[fx, fy, fz + 1.0], [fx + 1.0, fy, fz + 1.0], [fx + 1.0, fy + 1.0, fz + 1.0], [fx, fy + 1.0, fz + 1.0]], [0.0, 0.0, 1.0], 2),
                        ((0, 0, -1), [[fx + 1.0, fy, fz], [fx, fy, fz], [fx, fy + 1.0, fz], [fx + 1.0, fy + 1.0, fz]], [0.0, 0.0, -1.0], 2),
                        ((1, 0, 0), [[fx + 1.0, fy, fz + 1.0], [fx + 1.0, fy, fz], [fx + 1.0, fy + 1.0, fz], [fx + 1.0, fy + 1.0, fz + 1.0]], [1.0, 0.0, 0.0], 2),
                        ((-1, 0, 0), [[fx, fy, fz], [fx, fy, fz + 1.0], [fx, fy + 1.0, fz + 1.0], [fx, fy + 1.0, fz]], [-1.0, 0.0, 0.0], 2),
                    ];

                    for ((dx, dy, dz), quad, normal, face_dir) in faces {
                        let neighbor_id = world.get_block(wx + dx, wy + dy, wz + dz);
                        let is_water = block_id == "water" || block_id == "flowing_water";
                        let should_render = if is_water || block_id == "oak_leaves" {
                            neighbor_id == "air"
                        } else {
                            !world.is_solid(wx + dx, wy + dy, wz + dz)
                        };

                        if should_render {
                            let has_unique_top = def.top_texture != def.side_base_texture || def.color_tint.is_some();

                            if is_water {
                                water_mesh_builder.add_quad(quad, normal, true, 0);
                            } else if face_dir == 0 && has_unique_top {
                                top_mesh_builders.entry(block_id.clone()).or_default().add_quad(quad, normal, false, 0);
                            } else {
                                base_mesh_builders.entry(block_id.clone()).or_default().add_quad(quad, normal, false, 0);
                            }

                            if !is_water && face_dir == 2 && def.side_overlay_texture.is_some() {
                                overlay_mesh_builders.entry(block_id.clone()).or_default().add_quad(quad, normal, false, 0);
                            }
                        }
                    }
                }
            }
        }
    }

    for (block_id, builder) in base_mesh_builders {
        if let Some(def) = world.block_map.get(&block_id) {
            let base_tint = if let Some([r, g, b]) = def.color_tint { Color::srgb(r, g, b) } else { Color::WHITE };
            let alpha_mode = if block_id == "oak_leaves" { AlphaMode::Mask(0.5) } else { AlphaMode::Opaque };
            let cull_mode = if block_id == "oak_leaves" { None } else { Some(BevyCullMode::Back) };

            let mat = materials.add(StandardMaterial {
                base_color_texture: Some(asset_server.load(&def.side_base_texture)),
                base_color: if block_id == "oak_leaves" { base_tint } else { Color::WHITE },
                alpha_mode,
                perceptual_roughness: 1.0,
                reflectance: 0.0,
                cull_mode,
                ..default()
            });

            commands.spawn((
                ChunkMeshEntity,
                Mesh3d(meshes.add(builder.build())),
                MeshMaterial3d(mat),
                Transform::IDENTITY,
            ));
        }
    }

    for (block_id, builder) in top_mesh_builders {
        if let Some(def) = world.block_map.get(&block_id) {
            let base_tint = if let Some([r, g, b]) = def.color_tint { Color::srgb(r, g, b) } else { Color::WHITE };
            let alpha_mode = if block_id == "oak_leaves" { AlphaMode::Mask(0.5) } else { AlphaMode::Opaque };
            let cull_mode = if block_id == "oak_leaves" { None } else { Some(BevyCullMode::Back) };

            let mat = materials.add(StandardMaterial {
                base_color_texture: Some(asset_server.load(&def.top_texture)),
                base_color: base_tint,
                alpha_mode,
                perceptual_roughness: 1.0,
                reflectance: 0.0,
                cull_mode,
                ..default()
            });

            commands.spawn((
                ChunkMeshEntity,
                Mesh3d(meshes.add(builder.build())),
                MeshMaterial3d(mat),
                Transform::IDENTITY,
            ));
        }
    }

    for (block_id, builder) in overlay_mesh_builders {
        if let Some(def) = world.block_map.get(&block_id) {
            if let Some(ref overlay_path) = def.side_overlay_texture {
                let base_tint = if let Some([r, g, b]) = def.color_tint { Color::srgb(r, g, b) } else { Color::WHITE };
                let mat = materials.add(StandardMaterial {
                    base_color_texture: Some(asset_server.load(overlay_path)),
                    base_color: base_tint,
                    alpha_mode: AlphaMode::Mask(0.5),
                    perceptual_roughness: 1.0,
                    reflectance: 0.0,
                    cull_mode: None,
                    ..default()
                });

                commands.spawn((
                    ChunkMeshEntity,
                    Mesh3d(meshes.add(builder.build())),
                    MeshMaterial3d(mat),
                    Transform::IDENTITY,
                ));
            }
        }
    }

    if !water_mesh_builder.positions.is_empty() {
        let water_def = world.block_map.get("water").unwrap();
        let water_mat = materials.add(StandardMaterial {
            base_color_texture: Some(asset_server.load(&water_def.side_base_texture)),
            base_color: Color::srgb(0.24, 0.53, 0.90),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.1,
            reflectance: 0.5,
            cull_mode: None,
            ..default()
        });

        commands.spawn((
            ChunkMeshEntity,
            WaterMeshEntity,
            Mesh3d(meshes.add(water_mesh_builder.build())),
            MeshMaterial3d(water_mat),
            Transform::IDENTITY,
        ));
    }
}

use bevy::render::render_resource::Face as BevyCullMode;

fn fbm_noise(x: f32, z: f32) -> f32 {
    let mut total = 0.0;
    let mut frequency = 1.0;
    let mut amplitude = 1.0;
    let mut max_val = 0.0;

    for _ in 0..3 {
        total += simple_noise(x * frequency, z * frequency) * amplitude;
        max_val += amplitude;
        amplitude *= 0.5;
        frequency *= 2.0;
    }

    total / max_val
}

fn simple_noise(x: f32, z: f32) -> f32 {
    let xi = x.floor() as i32;
    let zi = z.floor() as i32;
    let xf = x - x.floor();
    let zf = z - z.floor();

    let u = xf * xf * (3.0 - 2.0 * xf);
    let v = zf * zf * (3.0 - 2.0 * zf);

    let n00 = pseudo_random_hash(xi, zi);
    let n10 = pseudo_random_hash(xi + 1, zi);
    let n01 = pseudo_random_hash(xi, zi + 1);
    let n11 = pseudo_random_hash(xi + 1, zi + 1);

    let nx0 = n00 + u * (n10 - n00);
    let nx1 = n01 + u * (n11 - n01);

    nx0 + v * (nx1 - nx0)
}

fn pseudo_random_hash(x: i32, z: i32) -> f32 {
    let mut n = x.wrapping_mul(374761393) ^ z.wrapping_mul(668265263);
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    (n as u32 & 0x007FFFFF) as f32 / 8388607.0
}

#[derive(Default)]
struct QuadMeshBuilder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl QuadMeshBuilder {
    fn add_quad(&mut self, quad: [[f32; 3]; 4], normal: [f32; 3], is_water: bool, _frame_index: usize) {
        let start_idx = self.positions.len() as u32;
        
        let quad_uvs = if is_water {
            let frame_h = 1.0 / 16.0;
            let v_start = 0.0;
            [
                [0.0, v_start + frame_h],
                [1.0, v_start + frame_h],
                [1.0, v_start],
                [0.0, v_start],
            ]
        } else {
            [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]
        };

        for (i, pos) in quad.iter().enumerate() {
            self.positions.push(*pos);
            self.normals.push(normal);
            self.uvs.push(quad_uvs[i]);
        }

        self.indices.extend_from_slice(&[
            start_idx,
            start_idx + 1,
            start_idx + 2,
            start_idx,
            start_idx + 2,
            start_idx + 3,
        ]);
    }

    fn build(self) -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs);
        mesh.insert_indices(Indices::U32(self.indices));
        mesh
    }
}