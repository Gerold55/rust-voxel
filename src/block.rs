use bevy::prelude::*;
use bevy::render::{
    mesh::{Indices, PrimitiveTopology},
    primitives::Aabb,
    render_asset::RenderAssetUsages,
};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const CHUNK_X: usize = 16;
pub const CHUNK_Y: usize = 256;
pub const CHUNK_Z: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}

#[derive(Component)]
pub struct ChunkMeshEntity {
    pub pos: ChunkPos,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BlockDefinition {
    pub id: String,
    pub name: String,
    pub is_solid: bool,
    pub is_transparent: Option<bool>,
    pub double_sided: Option<bool>,
    pub alpha_mask: Option<f32>,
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
pub struct StructureDefinition {
    pub id: String,
    pub spawn_chance: f32,
    pub valid_ground_blocks: Vec<String>,
    pub trunk_block: String,
    pub leaf_block: String,
    pub min_height: usize,
    pub max_height: usize,
    pub leaf_radius: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StructureConfigFile {
    pub structures: Vec<StructureDefinition>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SunSettings {
    pub position: [f32; 3],
    pub brightness: f32,
    pub size: f32,
    pub texture: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConfigFile {
    pub blocks: Option<Vec<BlockDefinition>>,
    pub sun_settings: Option<SunSettings>,
}

#[derive(Resource, Default)]
pub struct ChunkWorld {
    pub chunks: HashMap<ChunkPos, Vec<Vec<Vec<String>>>>,
    pub block_map: HashMap<String, BlockDefinition>,
    pub terrain_settings: crate::TerrainSettings,
    pub biomes: Vec<crate::BiomeDefinition>,
    pub structures: Vec<StructureDefinition>,
    pub modified_chunks: std::collections::HashSet<ChunkPos>,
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
            self.modified_chunks.insert(c_pos);
        }
    }

    pub fn is_solid(&self, world_x: i32, world_y: i32, world_z: i32) -> bool {
        let block_id = self.get_block(world_x, world_y, world_z);
        if block_id == "air" {
            return false;
        }
        self.block_map.get(&block_id).map_or(false, |def| def.is_solid)
    }

    pub fn is_opaque(&self, world_x: i32, world_y: i32, world_z: i32) -> bool {
        let block_id = self.get_block(world_x, world_y, world_z);
        if block_id == "air" {
            return false;
        }
        self.block_map.get(&block_id).map_or(false, |def| {
            def.is_solid && !def.is_transparent.unwrap_or(false)
        })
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
                    self.modified_chunks.insert(c_pos);
                }
            }
        }
    }
}

pub fn grass_tick_system(time: Res<Time>, mut timer: Local<f32>, mut world: ResMut<ChunkWorld>) {
    *timer += time.delta_secs();
    if *timer >= 1.5 {
        *timer = 0.0;
        world.tick_random_blocks(12);
    }
}

pub fn resolve_block_texture_path(path: &str) -> String {
    if path.contains("://") {
        return path.to_string();
    }

    let cleaned = path.replace('\\', "/");
    let trimmed = cleaned.trim_start_matches('/');

    let file_name = if trimmed.starts_with("games/") {
        return format!("games://{}", &trimmed[6..]);
    } else if trimmed.starts_with("textures/") {
        &trimmed[9..]
    } else {
        trimmed
    };

    format!("games://craft_and_ruin/mods/core/textures/{}", file_name)
}

pub fn get_block_tint(def: &BlockDefinition, block_id: &str) -> Color {
    if let Some([r, g, b]) = def.color_tint {
        Color::srgb(r, g, b)
    } else if block_id.contains("leaves") {
        Color::srgb(0.28, 0.52, 0.32)
    } else if block_id == "grass" {
        Color::srgb(0.42, 0.72, 0.28)
    } else {
        Color::WHITE
    }
}

pub fn incremental_chunk_mesh_system(
    mut commands: Commands,
    mut world: ResMut<ChunkWorld>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
    query: Query<(Entity, &ChunkMeshEntity)>,
) {
    if world.modified_chunks.is_empty() {
        return;
    }

    let mut chunks_to_update = world.modified_chunks.drain().collect::<Vec<_>>();
    let current_batch: Vec<ChunkPos> = chunks_to_update.drain(0..chunks_to_update.len().min(2)).collect();
    
    for pos in chunks_to_update {
        world.modified_chunks.insert(pos);
    }

    let mut existing_entities: HashMap<ChunkPos, Vec<Entity>> = HashMap::new();
    for (entity, mesh_entity) in query.iter() {
        if current_batch.contains(&mesh_entity.pos) {
            existing_entities.entry(mesh_entity.pos).or_default().push(entity);
        }
    }

    for c_pos in current_batch {
        if let Some(voxels) = world.chunks.get(&c_pos) {
            let mut base_mesh_builders: HashMap<String, QuadMeshBuilder> = HashMap::new();
            let mut top_mesh_builders: HashMap<String, QuadMeshBuilder> = HashMap::new();
            let mut overlay_mesh_builders: HashMap<String, QuadMeshBuilder> = HashMap::new();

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
                        let size = 1.0;

                        // Per-face directional shading multipliers
                        let faces = [
                            // Top Face (0)
                            ((0, 1, 0), [[fx, fy + size, fz + size], [fx + size, fy + size, fz + size], [fx + size, fy + size, fz], [fx, fy + size, fz]], [0.0, 1.0, 0.0], 0, [1.0, 1.0, 1.0, 1.0]),
                            // Bottom Face (1)
                            ((0, -1, 0), [[fx, fy, fz], [fx + size, fy, fz], [fx + size, fy, fz + size], [fx, fy, fz + size]], [0.0, -1.0, 0.0], 1, [0.5, 0.5, 0.5, 1.0]),
                            // South Face (+Z)
                            ((0, 0, 1), [[fx, fy, fz + size], [fx + size, fy, fz + size], [fx + size, fy + size, fz + size], [fx, fy + size, fz + size]], [0.0, 0.0, 1.0], 2, [0.8, 0.8, 0.8, 1.0]),
                            // North Face (-Z)
                            ((0, 0, -1), [[fx + size, fy, fz], [fx, fy, fz], [fx, fy + size, fz], [fx + size, fy + size, fz]], [0.0, 0.0, -1.0], 2, [0.8, 0.8, 0.8, 1.0]),
                            // East Face (+X)
                            ((1, 0, 0), [[fx + size, fy, fz + size], [fx + size, fy, fz], [fx + size, fy + size, fz], [fx + size, fy + size, fz + size]], [1.0, 0.0, 0.0], 2, [0.65, 0.65, 0.65, 1.0]),
                            // West Face (-X)
                            ((-1, 0, 0), [[fx, fy, fz], [fx, fy, fz + size], [fx, fy + size, fz + size], [fx, fy + size, fz]], [-1.0, 0.0, 0.0], 2, [0.65, 0.65, 0.65, 1.0]),
                        ];

                        for ((dx, dy, dz), quad, normal, face_dir, face_color) in faces {
                            let neighbor_id = world.get_block(wx + dx, wy + dy, wz + dz);
                            let is_curr_transparent = def.is_transparent.unwrap_or(false);
                            let is_curr_leaf = block_id.contains("leaves");

                            let should_render = if is_curr_transparent || is_curr_leaf {
                                if neighbor_id == *block_id || (is_curr_leaf && neighbor_id.contains("leaves")) {
                                    false
                                } else {
                                    !world.is_opaque(wx + dx, wy + dy, wz + dz)
                                }
                            } else {
                                !world.is_opaque(wx + dx, wy + dy, wz + dz)
                            };

                            if should_render {
                                let has_unique_top = def.top_texture != def.side_base_texture;

                                if face_dir == 0 && has_unique_top {
                                    top_mesh_builders.entry(block_id.clone()).or_default().add_quad(quad, normal, face_color);
                                } else {
                                    base_mesh_builders.entry(block_id.clone()).or_default().add_quad(quad, normal, face_color);

                                    if face_dir == 2 && def.side_overlay_texture.is_some() {
                                        overlay_mesh_builders.entry(block_id.clone()).or_default().add_quad(quad, normal, face_color);
                                    }
                                }
                            }
                        }
                    }
                }
            }

            let min_bounds = Vec3::new(chunk_world_x as f32, 0.0, chunk_world_z as f32);
            let max_bounds = min_bounds + Vec3::new(CHUNK_X as f32, CHUNK_Y as f32, CHUNK_Z as f32);
            let aabb = Aabb::from_min_max(min_bounds, max_bounds);

            // 1. Build Base Mesh
            for (block_id, builder) in base_mesh_builders {
                if let Some(def) = world.block_map.get(&block_id) {
                    let is_leaf = block_id.contains("leaves");
                    let is_transparent = def.is_transparent.unwrap_or(false) || is_leaf;
                    let is_double_sided = def.double_sided.unwrap_or(false) || is_leaf;
                    let has_overlay = def.side_overlay_texture.is_some();

                    let base_tint = if is_leaf {
                        get_block_tint(def, &block_id)
                    } else if has_overlay {
                        Color::WHITE
                    } else {
                        get_block_tint(def, &block_id)
                    };

                    let alpha_mode = if let Some(cutoff) = def.alpha_mask {
                        AlphaMode::Mask(cutoff)
                    } else if is_transparent {
                        AlphaMode::Mask(0.5)
                    } else {
                        AlphaMode::Opaque
                    };

                    let cull_mode = if is_double_sided {
                        None
                    } else {
                        Some(bevy::render::render_resource::Face::Back)
                    };

                    let mat = materials.add(StandardMaterial {
                        base_color_texture: Some(asset_server.load(resolve_block_texture_path(&def.side_base_texture))),
                        base_color: base_tint,
                        alpha_mode,
                        perceptual_roughness: 0.95,
                        reflectance: 0.05,
                        cull_mode,
                        fog_enabled: true,
                        ..default()
                    });

                    commands.spawn((
                        ChunkMeshEntity { pos: c_pos },
                        Mesh3d(meshes.add(builder.build())),
                        MeshMaterial3d(mat),
                        Transform::IDENTITY,
                        aabb,
                    ));
                }
            }

            // 2. Build Top Mesh
            for (block_id, builder) in top_mesh_builders {
                if let Some(def) = world.block_map.get(&block_id) {
                    let is_leaf = block_id.contains("leaves");
                    let is_transparent = def.is_transparent.unwrap_or(false) || is_leaf;
                    let is_double_sided = def.double_sided.unwrap_or(false) || is_leaf;
                    let top_tint = get_block_tint(def, &block_id);

                    let alpha_mode = if let Some(cutoff) = def.alpha_mask {
                        AlphaMode::Mask(cutoff)
                    } else if is_transparent {
                        AlphaMode::Mask(0.5)
                    } else {
                        AlphaMode::Opaque
                    };

                    let cull_mode = if is_double_sided {
                        None
                    } else {
                        Some(bevy::render::render_resource::Face::Back)
                    };

                    let mat = materials.add(StandardMaterial {
                        base_color_texture: Some(asset_server.load(resolve_block_texture_path(&def.top_texture))),
                        base_color: top_tint,
                        alpha_mode,
                        perceptual_roughness: 0.95,
                        reflectance: 0.05,
                        cull_mode,
                        fog_enabled: true,
                        ..default()
                    });

                    commands.spawn((
                        ChunkMeshEntity { pos: c_pos },
                        Mesh3d(meshes.add(builder.build())),
                        MeshMaterial3d(mat),
                        Transform::IDENTITY,
                        aabb,
                    ));
                }
            }

            // 3. Build Overlay Mesh
            for (block_id, builder) in overlay_mesh_builders {
                if let Some(def) = world.block_map.get(&block_id) {
                    if let Some(ref overlay_path) = def.side_overlay_texture {
                        let overlay_tint = get_block_tint(def, &block_id);
                        let mat = materials.add(StandardMaterial {
                            base_color_texture: Some(asset_server.load(resolve_block_texture_path(overlay_path))),
                            base_color: overlay_tint,
                            alpha_mode: AlphaMode::Mask(0.5),
                            perceptual_roughness: 0.95,
                            reflectance: 0.05,
                            cull_mode: Some(bevy::render::render_resource::Face::Back),
                            fog_enabled: true,
                            ..default()
                        });

                        commands.spawn((
                            ChunkMeshEntity { pos: c_pos },
                            Mesh3d(meshes.add(builder.build())),
                            MeshMaterial3d(mat),
                            Transform::IDENTITY,
                            aabb,
                        ));
                    }
                }
            }

            if let Some(old_list) = existing_entities.get(&c_pos) {
                for old_e in old_list {
                    commands.entity(*old_e).despawn();
                }
            }
        }
    }
}

pub fn get_biome_at<'a>(world_x: f32, world_z: f32, biomes: &'a [crate::BiomeDefinition]) -> Option<&'a crate::BiomeDefinition> {
    if biomes.is_empty() {
        return None;
    }

    let temp_noise = (fbm_noise(world_x * 0.0015, world_z * 0.0015) + 1.0) * 0.5;
    let humid_noise = (fbm_noise((world_x + 8000.0) * 0.0015, (world_z + 8000.0) * 0.0015) + 1.0) * 0.5;

    let mut closest = &biomes[0];
    let mut min_dist_sq = f32::MAX;

    for biome in biomes {
        let dt = temp_noise - biome.temperature;
        let dh = humid_noise - biome.humidity;
        let dist_sq = dt * dt + dh * dh;

        if dist_sq < min_dist_sq {
            min_dist_sq = dist_sq;
            closest = biome;
        }
    }

    Some(closest)
}

pub fn generate_chunk_voxels(
    cx: i32,
    cz: i32,
    settings: &crate::TerrainSettings,
    biomes: &[crate::BiomeDefinition],
    structures: &[StructureDefinition],
) -> Vec<Vec<Vec<String>>> {
    let mut voxels = vec![vec![vec!["air".to_string(); CHUNK_Z]; CHUNK_Y]; CHUNK_X];

    for x in 0..CHUNK_X {
        for z in 0..CHUNK_Z {
            let world_x = (cx * CHUNK_X as i32) + x as i32;
            let world_z = (cz * CHUNK_Z as i32) + z as i32;

            let selected_biome = get_biome_at(world_x as f32, world_z as f32, biomes);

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

    for struct_def in structures {
        let chunk_hash = pseudo_random_hash(cx, cz);
        if chunk_hash < struct_def.spawn_chance {
            let spot_x = ((pseudo_random_hash(cx + 10, cz) * (CHUNK_X - 4) as f32) as usize) + 2;
            let spot_z = ((pseudo_random_hash(cx, cz + 10) * (CHUNK_Z - 4) as f32) as usize) + 2;

            let mut surface_y = 0;
            for y in (0..CHUNK_Y).rev() {
                if voxels[spot_x][y][spot_z] != "air" {
                    surface_y = y;
                    break;
                }
            }

            let ground_block = &voxels[spot_x][surface_y][spot_z];
            if struct_def.valid_ground_blocks.contains(ground_block) {
                spawn_procedural_tree(
                    &mut voxels,
                    spot_x,
                    surface_y + 1,
                    spot_z,
                    struct_def,
                );
            }
        }
    }

    voxels
}

fn spawn_procedural_tree(
    voxels: &mut Vec<Vec<Vec<String>>>,
    start_x: usize,
    start_y: usize,
    start_z: usize,
    def: &StructureDefinition,
) {
    let height = def.min_height + (def.max_height.saturating_sub(def.min_height) / 2);

    for y_off in 0..height {
        let y = start_y + y_off;
        if y < CHUNK_Y {
            voxels[start_x][y][start_z] = def.trunk_block.clone();
        }
    }

    let leaf_base = start_y + (height / 2);
    let leaf_top = start_y + height;
    let rad = def.leaf_radius as i32;

    for y in leaf_base..=leaf_top {
        if y >= CHUNK_Y { continue; }
        let current_rad = if y >= leaf_top - 1 { 1 } else { rad };

        for x_off in -current_rad..=current_rad {
            for z_off in -current_rad..=current_rad {
                let nx = start_x as i32 + x_off;
                let nz = start_z as i32 + z_off;

                if nx >= 0 && nx < CHUNK_X as i32 && nz >= 0 && nz < CHUNK_Z as i32 {
                    let ux = nx as usize;
                    let uz = nz as usize;

                    if current_rad == rad && x_off.abs() == rad && z_off.abs() == rad {
                        continue;
                    }

                    if voxels[ux][y][uz] == "air" {
                        voxels[ux][y][uz] = def.leaf_block.clone();
                    }
                }
            }
        }
    }
}

pub fn fbm_noise(x: f32, z: f32) -> f32 {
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

pub fn simple_noise(x: f32, z: f32) -> f32 {
    let xi = x.floor() as i32;
    let zi = z.floor() as i32;
    let xf = x - x.floor();
    let zf = z - z.floor();

    let u = xf * xf * (3.0 - 2.0 * xf);
    let v = zf * zf * (3.0 - 2.0 * zf);

    let n00 = pseudo_random_hash(xi, zi);
    let n10 = pseudo_random_hash(xi + 1, zi);
    let n01_val = pseudo_random_hash(xi, zi + 1);
    let n11_val = pseudo_random_hash(xi + 1, zi + 1);

    let nx0 = n00 + u * (n10 - n00);
    let nx1 = n01_val + u * (n11_val - n01_val);

    nx0 + v * (nx1 - nx0)
}

fn pseudo_random_hash(x: i32, z: i32) -> f32 {
    let mut n = x.wrapping_mul(374761393) ^ z.wrapping_mul(668265263);
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    (n as u32 & 0x007FFFFF) as f32 / 8388607.0
}

#[derive(Default)]
pub struct QuadMeshBuilder {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl QuadMeshBuilder {
    pub fn add_quad(&mut self, quad: [[f32; 3]; 4], normal: [f32; 3], color: [f32; 4]) {
        let start_idx = self.positions.len() as u32;
        let quad_uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];

        for (i, pos) in quad.iter().enumerate() {
            self.positions.push(*pos);
            self.normals.push(normal);
            self.uvs.push(quad_uvs[i]);
            self.colors.push(color);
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

    pub fn build(self) -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh.insert_indices(Indices::U32(self.indices));
        mesh
    }
}