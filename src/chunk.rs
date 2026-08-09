use bevy::prelude::*;
use bevy::render::{
    mesh::{Indices, PrimitiveTopology},
    render_asset::RenderAssetUsages,
};
use rand::Rng;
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

#[derive(Resource, Default)]
pub struct ChunkWorld {
    pub chunks: HashMap<ChunkPos, Vec<Vec<Vec<String>>>>,
    pub block_map: HashMap<String, crate::BlockDefinition>,
    pub terrain_settings: crate::TerrainSettings,
    pub biomes: Vec<crate::BiomeDefinition>,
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
        if block_id == "air" || block_id == "oak_leaves" || block_id == "glass_pane" {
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

    let chunks_to_update = world.modified_chunks.drain().collect::<Vec<_>>();

    for (entity, mesh_entity) in query.iter() {
        if chunks_to_update.contains(&mesh_entity.pos) {
            commands.entity(entity).despawn();
        }
    }

    for c_pos in chunks_to_update {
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
                            
                            let should_render = if block_id == "oak_leaves" {
                                neighbor_id == "air"
                            } else {
                                !world.is_solid(wx + dx, wy + dy, wz + dz)
                            };

                            if should_render {
                                let has_unique_top = def.top_texture != def.side_base_texture || def.color_tint.is_some();

                                if face_dir == 0 && has_unique_top {
                                    top_mesh_builders.entry(block_id.clone()).or_default().add_quad(quad, normal);
                                } else {
                                    base_mesh_builders.entry(block_id.clone()).or_default().add_quad(quad, normal);
                                }

                                if face_dir == 2 && def.side_overlay_texture.is_some() {
                                    overlay_mesh_builders.entry(block_id.clone()).or_default().add_quad(quad, normal);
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
                    let cull_mode = if block_id == "oak_leaves" { None } else { Some(bevy::render::render_resource::Face::Back) };

                    let mat = materials.add(StandardMaterial {
                        base_color_texture: Some(asset_server.load(&def.side_base_texture)),
                        base_color: if block_id == "oak_leaves" { base_tint } else { Color::WHITE },
                        alpha_mode,
                        perceptual_roughness: 1.0,
                        reflectance: 0.0,
                        cull_mode,
                        fog_enabled: true,
                        ..default()
                    });

                    commands.spawn((
                        ChunkMeshEntity { pos: c_pos },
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
                    let cull_mode = if block_id == "oak_leaves" { None } else { Some(bevy::render::render_resource::Face::Back) };

                    let mat = materials.add(StandardMaterial {
                        base_color_texture: Some(asset_server.load(&def.top_texture)),
                        base_color: base_tint,
                        alpha_mode,
                        perceptual_roughness: 1.0,
                        reflectance: 0.0,
                        cull_mode,
                        fog_enabled: true,
                        ..default()
                    });

                    commands.spawn((
                        ChunkMeshEntity { pos: c_pos },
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
                            fog_enabled: true,
                            ..default()
                        });

                        commands.spawn((
                            ChunkMeshEntity { pos: c_pos },
                            Mesh3d(meshes.add(builder.build())),
                            MeshMaterial3d(mat),
                            Transform::IDENTITY,
                        ));
                    }
                }
            }
        }
    }
}

pub fn generate_chunk_voxels(
    cx: i32,
    cz: i32,
    settings: &crate::TerrainSettings,
    biomes: &[crate::BiomeDefinition],
) -> Vec<Vec<Vec<String>>> {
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

    voxels
}

fn generate_tree(voxels: &mut Vec<Vec<Vec<String>>>, start_x: usize, start_y: usize, start_z: usize) {
    let trunk_height = 7;
    
    for y_offset in 0..trunk_height {
        let y = start_y + y_offset;
        if y < CHUNK_Y {
            voxels[start_x][y][start_z] = "wood".to_string();
        }
    }

    let leaf_base_y = start_y + 3;
    let leaf_top_y = start_y + trunk_height;

    for y in leaf_base_y..=leaf_top_y {
        if y >= CHUNK_Y { continue; }

        let radius = if y >= leaf_top_y - 1 { 1 } else { 2 };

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
    pub indices: Vec<u32>,
}

impl QuadMeshBuilder {
    pub fn add_quad(&mut self, quad: [[f32; 3]; 4], normal: [f32; 3]) {
        let start_idx = self.positions.len() as u32;
        let quad_uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];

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

    pub fn build(self) -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs);
        mesh.insert_indices(Indices::U32(self.indices));
        mesh
    }
}