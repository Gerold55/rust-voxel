use bevy::{
    prelude::*,
    render::{
        mesh::{Indices, PrimitiveTopology},
        render_asset::RenderAssetUsages,
    },
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs, path::PathBuf};

use crate::block::QuadMeshBuilder;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelElementFace {
    pub texture: String,
    pub uv: Option<[f32; 4]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelElementFaces {
    pub up: Option<ModelElementFace>,
    pub down: Option<ModelElementFace>,
    pub north: Option<ModelElementFace>,
    pub south: Option<ModelElementFace>,
    pub west: Option<ModelElementFace>,
    pub east: Option<ModelElementFace>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelElement {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub faces: ModelElementFaces,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BlockModelDefinition {
    pub parent: Option<String>,
    pub textures: Option<HashMap<String, String>>,
    pub elements: Option<Vec<ModelElement>>,
}

#[derive(Resource, Default)]
pub struct ModelRegistry {
    pub models: HashMap<String, BlockModelDefinition>,
}

pub struct ModelLoaderPlugin;

impl Plugin for ModelLoaderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ModelRegistry>()
            .add_systems(Startup, load_models_system);
    }
}

fn load_models_system(mut registry: ResMut<ModelRegistry>) {
    let games_dir = PathBuf::from("games");
    if !games_dir.exists() {
        return;
    }

    if let Ok(game_entries) = fs::read_dir(games_dir) {
        for game_entry in game_entries.flatten() {
            let game_path = game_entry.path();
            let mods_dir = game_path.join("mods");

            if mods_dir.exists() {
                if let Ok(mod_entries) = fs::read_dir(mods_dir) {
                    for mod_entry in mod_entries.flatten() {
                        let models_dir = mod_entry.path().join("models").join("block");
                        if models_dir.exists() {
                            load_models_from_folder(&models_dir, &mut registry);
                        }
                    }
                }
            }
        }
    }

    println!("[Model Loader] Registered {} custom block models.", registry.models.len());
}

fn load_models_from_folder(dir: &PathBuf, registry: &mut ResMut<ModelRegistry>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("json") {
                if let Ok(content) = fs::read_to_string(&path) {
                    if let Ok(model_def) = serde_json::from_str::<BlockModelDefinition>(&content) {
                        if let Some(file_stem) = path.file_stem().and_then(|s| s.to_str()) {
                            registry.models.insert(file_stem.to_string(), model_def);
                        }
                    }
                }
            }
        }
    }
}

impl ModelRegistry {
    pub fn build_model_mesh(&self, model_id: &str) -> Option<Mesh> {
        let model_def = self.models.get(model_id)?;
        let elements = model_def.elements.as_ref()?;

        let mut builder = QuadMeshBuilder::default();

        // Directional shading color multipliers matching Minecraft-style lighting
        let color_top = [1.0, 1.0, 1.0, 1.0];
        let color_bottom = [0.5, 0.5, 0.5, 1.0];
        let color_z_side = [0.8, 0.8, 0.8, 1.0];
        let color_x_side = [0.65, 0.65, 0.65, 1.0];

        for element in elements {
            let min_x = element.from[0] / 16.0;
            let min_y = element.from[1] / 16.0;
            let min_z = element.from[2] / 16.0;

            let max_x = element.to[0] / 16.0;
            let max_y = element.to[1] / 16.0;
            let max_z = element.to[2] / 16.0;

            // Top Face
            if element.faces.up.is_some() {
                builder.add_quad(
                    [[min_x, max_y, min_z], [max_x, max_y, min_z], [max_x, max_y, max_z], [min_x, max_y, max_z]],
                    [0.0, 1.0, 0.0],
                    color_top,
                );
            }

            // Bottom Face
            if element.faces.down.is_some() {
                builder.add_quad(
                    [[min_x, min_y, max_z], [max_x, min_y, max_z], [max_x, min_y, min_z], [min_x, min_y, min_z]],
                    [0.0, -1.0, 0.0],
                    color_bottom,
                );
            }

            // North Face (Z-Side)
            if element.faces.north.is_some() {
                builder.add_quad(
                    [[max_x, min_y, min_z], [min_x, min_y, min_z], [min_x, max_y, min_z], [max_x, max_y, min_z]],
                    [0.0, 0.0, -1.0],
                    color_z_side,
                );
            }

            // South Face (Z-Side)
            if element.faces.south.is_some() {
                builder.add_quad(
                    [[min_x, min_y, max_z], [max_x, min_y, max_z], [max_x, max_y, max_z], [min_x, max_y, max_z]],
                    [0.0, 0.0, 1.0],
                    color_z_side,
                );
            }

            // West Face (X-Side)
            if element.faces.west.is_some() {
                builder.add_quad(
                    [[min_x, min_y, min_z], [min_x, min_y, max_z], [min_x, max_y, max_z], [min_x, max_y, min_z]],
                    [-1.0, 0.0, 0.0],
                    color_x_side,
                );
            }

            // East Face (X-Side)
            if element.faces.east.is_some() {
                builder.add_quad(
                    [[max_x, min_y, max_z], [max_x, min_y, min_z], [max_x, max_y, min_z], [max_x, max_y, max_z]],
                    [1.0, 0.0, 0.0],
                    color_x_side,
                );
            }
        }

        Some(builder.build())
    }
}