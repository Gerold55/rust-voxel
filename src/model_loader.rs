use bevy::prelude::*;
use serde::Deserialize;
use std::{collections::HashMap, fs};
use crate::block::QuadMeshBuilder;

pub struct ModelLoaderPlugin;

impl Plugin for ModelLoaderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ModelRegistry>()
            .add_systems(Startup, load_model_definitions);
    }
}

/// The model type specified in the player's modding JSON file
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelType {
    Gltf,
    BlockbenchJson,
}

/// JSON schema for individual model entries in modding files
#[derive(Debug, Clone, Deserialize)]
pub struct ModelDefinition {
    pub id: String,
    pub model_type: ModelType,
    pub model_path: String,
    pub texture_path: Option<String>,
    #[serde(default = "default_scale")]
    pub scale: f32,
}

fn default_scale() -> f32 {
    1.0
}

/// Top-level container for `assets/models.json`
#[derive(Debug, Clone, Deserialize)]
pub struct ModelConfigFile {
    pub models: Vec<ModelDefinition>,
}

/// Resource holding loaded model definitions and cached Blockbench meshes
#[derive(Resource, Default)]
pub struct ModelRegistry {
    pub definitions: HashMap<String, ModelDefinition>,
    pub cached_json_meshes: HashMap<String, Handle<Mesh>>,
}

impl ModelRegistry {
    /// Spawns a model into the world by its modding ID
    pub fn spawn_model(
        &self,
        commands: &mut Commands,
        asset_server: &Res<AssetServer>,
        materials: &mut ResMut<Assets<StandardMaterial>>,
        model_id: &str,
        position: Vec3,
    ) -> Option<Entity> {
        let def = self.definitions.get(model_id)?;
        let transform = Transform::from_translation(position).with_scale(Vec3::splat(def.scale));

        match def.model_type {
            ModelType::Gltf => {
                // Load native GLTF / GLB Scene
                let scene_handle = asset_server.load(format!("{}#Scene0", def.model_path));
                Some(commands.spawn((
                    SceneRoot(scene_handle),
                    transform,
                )).id())
            }
            ModelType::BlockbenchJson => {
                // Fetch cached mesh built from Blockbench JSON
                let mesh_handle = self.cached_json_meshes.get(model_id)?.clone();

                let material_handle = if let Some(ref tex_path) = def.texture_path {
                    materials.add(StandardMaterial {
                        base_color_texture: Some(asset_server.load(tex_path)),
                        alpha_mode: AlphaMode::Mask(0.5),
                        perceptual_roughness: 1.0,
                        cull_mode: None,
                        ..default()
                    })
                } else {
                    materials.add(StandardMaterial::default())
                };

                Some(commands.spawn((
                    Mesh3d(mesh_handle),
                    MeshMaterial3d(material_handle),
                    transform,
                )).id())
            }
        }
    }
}

// Blockbench JSON schema parsing structures
#[derive(Deserialize, Debug)]
struct BlockbenchFace {
    #[serde(default)]
    uv: [f32; 4],
}

#[derive(Deserialize, Debug)]
struct BlockbenchElement {
    from: [f32; 3],
    to: [f32; 3],
    faces: HashMap<String, BlockbenchFace>,
}

#[derive(Deserialize, Debug)]
struct BlockbenchJsonSchema {
    elements: Option<Vec<BlockbenchElement>>,
}

fn load_model_definitions(
    mut registry: ResMut<ModelRegistry>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Ok(json_data) = fs::read_to_string("assets/models.json") else {
        warn!("No assets/models.json file found. Skipping custom model registration.");
        return;
    };

    let Ok(config) = serde_json::from_str::<ModelConfigFile>(&json_data) else {
        error!("Failed to parse assets/models.json");
        return;
    };

    for def in config.models {
        if def.model_type == ModelType::BlockbenchJson {
            let full_path = format!("assets/{}", def.model_path);
            if let Ok(model_data) = fs::read_to_string(&full_path) {
                if let Ok(schema) = serde_json::from_str::<BlockbenchJsonSchema>(&model_data) {
                    if let Some(elements) = schema.elements {
                        let mesh = parse_blockbench_elements(elements);
                        let handle = meshes.add(mesh);
                        registry.cached_json_meshes.insert(def.id.clone(), handle);
                    }
                }
            } else {
                error!("Could not read Blockbench model file at {}", full_path);
            }
        }
        registry.definitions.insert(def.id.clone(), def);
    }
    info!("Registered {} custom models from JSON config.", registry.definitions.len());
}

fn parse_blockbench_elements(elements: Vec<BlockbenchElement>) -> Mesh {
    let mut builder = QuadMeshBuilder::default();

    for elem in elements {
        // Blockbench uses a 0..16 scale for standard voxel blocks
        let min_x = elem.from[0] / 16.0;
        let min_y = elem.from[1] / 16.0;
        let min_z = elem.from[2] / 16.0;

        let max_x = elem.to[0] / 16.0;
        let max_y = elem.to[1] / 16.0;
        let max_z = elem.to[2] / 16.0;

        if elem.faces.contains_key("up") {
            builder.add_quad(
                [[min_x, max_y, min_z], [max_x, max_y, min_z], [max_x, max_y, max_z], [min_x, max_y, max_z]],
                [0.0, 1.0, 0.0],
            );
        }
        if elem.faces.contains_key("down") {
            builder.add_quad(
                [[min_x, min_y, max_z], [max_x, min_y, max_z], [max_x, min_y, min_z], [min_x, min_y, min_z]],
                [0.0, -1.0, 0.0],
            );
        }
        if elem.faces.contains_key("north") {
            builder.add_quad(
                [[max_x, min_y, min_z], [min_x, min_y, min_z], [min_x, max_y, min_z], [max_x, max_y, min_z]],
                [0.0, 0.0, -1.0],
            );
        }
        if elem.faces.contains_key("south") {
            builder.add_quad(
                [[min_x, min_y, max_z], [max_x, min_y, max_z], [max_x, max_y, max_z], [min_x, max_y, max_z]],
                [0.0, 0.0, 1.0],
            );
        }
        if elem.faces.contains_key("west") {
            builder.add_quad(
                [[min_x, min_y, min_z], [min_x, min_y, max_z], [min_x, max_y, max_z], [min_x, max_y, min_z]],
                [-1.0, 0.0, 0.0],
            );
        }
        if elem.faces.contains_key("east") {
            builder.add_quad(
                [[max_x, min_y, max_z], [max_x, min_y, min_z], [max_x, max_y, min_z], [max_x, max_y, max_z]],
                [1.0, 0.0, 0.0],
            );
        }
    }

    builder.build()
}