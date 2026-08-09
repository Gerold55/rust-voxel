use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Seek, Write},
    path::Path,
    thread,
};
use crossbeam_channel::{unbounded, Receiver, Sender};
use crate::block::{generate_chunk_voxels, ChunkPos, StructureDefinition};
use bevy::prelude::*;

pub enum DiskTaskRequest {
    Load(ChunkPos),
    Save(ChunkPos, Vec<Vec<Vec<String>>>),
}

pub enum DiskTaskResponse {
    Loaded(ChunkPos, Vec<Vec<Vec<String>>>),
}

#[derive(Resource)]
pub struct WorldIoSystem {
    pub request_tx: Sender<DiskTaskRequest>,
    pub response_rx: Receiver<DiskTaskResponse>,
    pub inflight_chunks: HashSet<ChunkPos>,
}

impl WorldIoSystem {
    pub fn new() -> Self {
        let (req_tx, req_rx) = unbounded::<DiskTaskRequest>();
        let (res_tx, res_rx) = unbounded::<DiskTaskResponse>();

        thread::spawn(move || {
            let _ = fs::create_dir_all("saves/regions");

            while let Ok(task) = req_rx.recv() {
                match task {
                    DiskTaskRequest::Load(pos) => {
                        let voxels = load_chunk_from_disk_or_gen_sync(pos, &[]);
                        let _ = res_tx.send(DiskTaskResponse::Loaded(pos, voxels));
                    }
                    DiskTaskRequest::Save(pos, voxels) => {
                        save_chunk_to_disk_sync(pos, &voxels);
                    }
                }
            }
        });

        Self {
            request_tx: req_tx,
            response_rx: res_rx,
            inflight_chunks: HashSet::new(),
        }
    }
}

pub fn load_chunk_from_disk_or_gen_sync(
    pos: ChunkPos,
    structures: &[StructureDefinition],
) -> Vec<Vec<Vec<String>>> {
    let region_x = pos.x.div_euclid(32);
    let region_z = pos.z.div_euclid(32);
    let file_path = format!("saves/regions/r.{}.{}.mca", region_x, region_z);

    if Path::new(&file_path).exists() {
        if let Ok(mut file) = File::open(&file_path) {
            let rel_x = pos.x.rem_euclid(32) as u64;
            let rel_z = pos.z.rem_euclid(32) as u64;
            let offset_index = (rel_x + rel_z * 32) * 4;

            let mut header = [0u8; 4096];
            if file.read_exact(&mut header).is_ok() {
                let idx = offset_index as usize;
                let sector_offset = u32::from_be_bytes([0, header[idx], header[idx + 1], header[idx + 2]]) as u64;

                if sector_offset > 0 {
                    let file_offset = sector_offset * 4096;
                    if file.seek(std::io::SeekFrom::Start(file_offset)).is_ok() {
                        let mut len_bytes = [0u8; 4];
                        if file.read_exact(&mut len_bytes).is_ok() {
                            let data_len = u32::from_be_bytes(len_bytes) as usize;
                            let mut buffer = vec![0u8; data_len];
                            if file.read_exact(&mut buffer).is_ok() {
                                if let Ok(decompressed) = miniz_oxide::inflate::decompress_to_vec_zlib(&buffer) {
                                    if let Ok(voxels) = serde_json::from_slice(&decompressed) {
                                        return voxels;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let default_terrain = crate::TerrainSettings {
        base_height: 60,
        height_variation: 20.0,
        noise_scale: 0.02,
        top_block: "grass_green".to_string(),
        dirt_block: "dirt".to_string(),
        dirt_depth: 3,
        stone_block: "stone".to_string(),
        bedrock_block: "bedrock".to_string(),
    };

    generate_chunk_voxels(pos.x, pos.z, &default_terrain, &[], structures)
}

pub fn save_chunk_to_disk_sync(pos: ChunkPos, voxels: &[Vec<Vec<String>>]) {
    let region_x = pos.x.div_euclid(32);
    let region_z = pos.z.div_euclid(32);
    let file_path = format!("saves/regions/r.{}.{}.mca", region_x, region_z);

    let Ok(json_data) = serde_json::to_vec(voxels) else { return; };
    let compressed_data = miniz_oxide::deflate::compress_to_vec_zlib(&json_data, 6);

    let mut header = [0u8; 4096];
    let mut file_data = Vec::new();

    if Path::new(&file_path).exists() {
        if let Ok(mut f) = File::open(&file_path) {
            let _ = f.read_exact(&mut header);
            let _ = f.read_to_end(&mut file_data);
        }
    }

    let rel_x = pos.x.rem_euclid(32) as usize;
    let rel_z = pos.z.rem_euclid(32) as usize;
    let header_idx = (rel_x + rel_z * 32) * 4;

    let total_len = compressed_data.len() + 4;
    let sectors_needed = (total_len + 4095) / 4096;

    let mut payload = (compressed_data.len() as u32).to_be_bytes().to_vec();
    payload.extend_from_slice(&compressed_data);

    let current_sector = (file_data.len() / 4096) + 1;

    header[header_idx] = ((current_sector >> 16) & 0xFF) as u8;
    header[header_idx + 1] = ((current_sector >> 8) & 0xFF) as u8;
    header[header_idx + 2] = (current_sector & 0xFF) as u8;
    header[header_idx + 3] = sectors_needed as u8;

    file_data.extend_from_slice(&payload);
    let padding = sectors_needed * 4096 - payload.len();
    file_data.extend(vec![0u8; padding]);

    if let Ok(mut f) = File::create(&file_path) {
        let _ = f.write_all(&header);
        let _ = f.write_all(&file_data);
    }
}