use bevy::{
    app::AppExit,
    prelude::*,
    window::CursorGrabMode,
};
use crate::{
    block::{resolve_block_texture_path, ChunkWorld},
    player::Player,
};

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<GameState>()
            .insert_resource(HotbarSelection::default())
            .add_systems(
                Startup,
                (spawn_fps_counter, spawn_debug_overlay, spawn_ui_menus, spawn_hotbar_ui),
            )
            .add_systems(
                Update,
                (
                    update_fps_system,
                    update_debug_overlay_system,
                    toggle_debug_overlay_system,
                    toggle_pause_and_inventory_system,
                    button_interaction_system,
                    hotbar_selection_system,
                    sync_menu_visibility_system,
                    sync_hotbar_ui_system,
                    creative_slot_click_system,
                    populate_creative_inventory_system,
                ),
            );
    }
}

// ============================================================================
// GAME STATES & RESOURCES
// ============================================================================

#[derive(States, Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum GameState {
    #[default]
    Playing,
    Paused,
    Settings,
    CreativeMenu,
}

#[derive(Resource)]
pub struct HotbarSelection {
    pub selected_slot: usize, // 0 to 8
    pub slots: [Option<String>; 9],
}

impl Default for HotbarSelection {
    fn default() -> Self {
        Self {
            selected_slot: 0,
            slots: [
                Some("grass_green".to_string()),
                Some("dirt".to_string()),
                Some("stone".to_string()),
                Some("bedrock".to_string()),
                Some("spruce_planks".to_string()),
                Some("sand".to_string()),
                None, None, None,
            ],
        }
    }
}

#[derive(Component)]
pub struct PauseMenuRoot;

#[derive(Component)]
pub struct SettingsMenuRoot;

#[derive(Component)]
pub struct CreativeMenuRoot;

#[derive(Component)]
pub struct CreativeGridContainer;

#[derive(Component)]
pub struct HotbarSlotUi(pub usize);

#[derive(Component)]
pub struct HotbarIconUi(pub usize);

#[derive(Component)]
pub struct CreativeSlotUi(pub String);

#[derive(Component)]
pub struct FpsText;

#[derive(Component)]
pub struct DebugOverlayText;

#[derive(Component)]
pub enum UiButtonAction {
    Resume,
    OpenSettings,
    BackToPause,
    ToggleFps,
    Quit,
}

const NORMAL_BUTTON: Color = Color::srgb(0.2, 0.2, 0.2);
const HOVERED_BUTTON: Color = Color::srgb(0.35, 0.35, 0.35);
const PRESSED_BUTTON: Color = Color::srgb(0.15, 0.45, 0.15);
const ACTIVE_SLOT_BORDER: Color = Color::srgb(1.0, 0.84, 0.0);
const INACTIVE_SLOT_BORDER: Color = Color::srgb(0.3, 0.3, 0.3);

// ============================================================================
// SETUP SYSTEMS
// ============================================================================

fn spawn_fps_counter(mut commands: Commands) {
    commands.spawn((
        FpsText,
        Text::new("FPS: 0"),
        TextFont {
            font_size: 16.0,
            ..default()
        },
        TextColor(Color::srgb(0.0, 1.0, 0.0)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(10.0),
            right: Val::Px(10.0),
            ..default()
        },
    ));
}

fn spawn_debug_overlay(mut commands: Commands) {
    commands.spawn((
        DebugOverlayText,
        Text::new("F3 Debug Menu Initializing..."),
        TextFont {
            font_size: 14.0,
            ..default()
        },
        TextColor(Color::srgb(1.0, 1.0, 1.0)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(10.0),
            left: Val::Px(10.0),
            padding: UiRect::all(Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        Visibility::Hidden,
    ));
}

fn spawn_hotbar_ui(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(15.0),
                left: Val::Percent(50.0),
                margin: UiRect::left(Val::Px(-243.0)),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.65)),
            BorderRadius::all(Val::Px(6.0)),
        ))
        .with_children(|parent| {
            for i in 0..9 {
                parent
                    .spawn((
                        HotbarSlotUi(i),
                        Node {
                            width: Val::Px(48.0),
                            height: Val::Px(48.0),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            border: UiRect::all(Val::Px(2.5)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.15, 0.15, 0.15, 0.85)),
                        BorderColor(if i == 0 { ACTIVE_SLOT_BORDER } else { INACTIVE_SLOT_BORDER }),
                        BorderRadius::all(Val::Px(4.0)),
                    ))
                    .with_children(|slot| {
                        slot.spawn((
                            Text::new(format!("{}", i + 1)),
                            TextFont { font_size: 11.0, ..default() },
                            TextColor(Color::srgb(0.7, 0.7, 0.7)),
                            Node {
                                position_type: PositionType::Absolute,
                                top: Val::Px(2.0),
                                left: Val::Px(4.0),
                                ..default()
                            },
                        ));

                        slot.spawn((
                            HotbarIconUi(i),
                            ImageNode::default(),
                            Node {
                                width: Val::Px(32.0),
                                height: Val::Px(32.0),
                                ..default()
                            },
                            Visibility::Hidden,
                        ));
                    });
            }
        });
}

fn spawn_ui_menus(mut commands: Commands) {
    // 1. PAUSE MENU
    commands
        .spawn((
            PauseMenuRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(15.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.7)),
            Visibility::Hidden,
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new("GAME PAUSED"),
                TextFont { font_size: 38.0, ..default() },
                TextColor(Color::WHITE),
            ));

            spawn_button(parent, "Resume Game", UiButtonAction::Resume);
            spawn_button(parent, "Settings", UiButtonAction::OpenSettings);
            spawn_button(parent, "Quit Game", UiButtonAction::Quit);
        });

    // 2. SETTINGS MENU
    commands
        .spawn((
            SettingsMenuRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(15.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.75)),
            Visibility::Hidden,
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new("SETTINGS"),
                TextFont { font_size: 38.0, ..default() },
                TextColor(Color::WHITE),
            ));

            spawn_button(parent, "Toggle FPS Counter", UiButtonAction::ToggleFps);
            spawn_button(parent, "Back to Pause Menu", UiButtonAction::BackToPause);
        });

    // 3. CREATIVE INVENTORY MENU
    commands
        .spawn((
            CreativeMenuRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(15.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.75)),
            Visibility::Hidden,
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new("CREATIVE INVENTORY (Click item to add to active slot)"),
                TextFont { font_size: 20.0, ..default() },
                TextColor(Color::WHITE),
            ));

            parent.spawn((
                CreativeGridContainer,
                Node {
                    width: Val::Px(380.0),
                    height: Val::Px(240.0),
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(10.0),
                    row_gap: Val::Px(10.0),
                    padding: UiRect::all(Val::Px(15.0)),
                    align_content: AlignContent::FlexStart,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.1, 0.1, 0.1, 0.9)),
                BorderRadius::all(Val::Px(8.0)),
            ));
        });
}

fn spawn_button(parent: &mut ChildBuilder, text: &str, action: UiButtonAction) {
    parent
        .spawn((
            Button,
            action,
            Node {
                width: Val::Px(220.0),
                height: Val::Px(50.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(NORMAL_BUTTON),
            BorderRadius::all(Val::Px(6.0)),
        ))
        .with_children(|btn| {
            btn.spawn((
                Text::new(text),
                TextFont { font_size: 18.0, ..default() },
                TextColor(Color::WHITE),
            ));
        });
}

// ============================================================================
// UPDATE SYSTEMS
// ============================================================================

fn hotbar_selection_system(
    keyboard_input: Res<ButtonInput<KeyCode>>,
    mut hotbar: ResMut<HotbarSelection>,
) {
    let keys = [
        KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3,
        KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6,
        KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9,
    ];

    for (idx, key) in keys.iter().enumerate() {
        if keyboard_input.just_pressed(*key) {
            hotbar.selected_slot = idx;
        }
    }
}

fn sync_hotbar_ui_system(
    hotbar: Res<HotbarSelection>,
    world_opt: Option<Res<ChunkWorld>>,
    asset_server: Res<AssetServer>,
    mut slot_query: Query<(&HotbarSlotUi, &mut BorderColor)>,
    mut icon_query: Query<(&HotbarIconUi, &mut ImageNode, &mut Visibility)>,
) {
    if !hotbar.is_changed() {
        return;
    }

    for (slot_ui, mut border_color) in slot_query.iter_mut() {
        let is_selected = slot_ui.0 == hotbar.selected_slot;
        *border_color = if is_selected { ACTIVE_SLOT_BORDER.into() } else { INACTIVE_SLOT_BORDER.into() };
    }

    for (icon_ui, mut image_node, mut visibility) in icon_query.iter_mut() {
        let slot_idx = icon_ui.0;
        let mut updated = false;

        if let Some(ref block_id) = hotbar.slots[slot_idx] {
            if let Some(ref world) = world_opt {
                if let Some(def) = world.block_map.get(block_id) {
                    let resolved_texture_path = resolve_block_texture_path(&def.top_texture);
                    image_node.image = asset_server.load(resolved_texture_path);
                    image_node.color = if let Some([r, g, b]) = def.color_tint {
                        Color::srgb(r, g, b)
                    } else {
                        Color::WHITE
                    };
                    *visibility = Visibility::Visible;
                    updated = true;
                }
            }
        }

        if !updated {
            *visibility = Visibility::Hidden;
        }
    }
}

fn populate_creative_inventory_system(
    world_opt: Option<Res<ChunkWorld>>,
    mut populated: Local<bool>,
    grid_query: Query<Entity, With<CreativeGridContainer>>,
    asset_server: Res<AssetServer>,
    mut commands: Commands,
) {
    if *populated {
        return;
    }

    if let Some(world) = world_opt {
        if let Ok(grid_entity) = grid_query.get_single() {
            commands.entity(grid_entity).with_children(|parent| {
                for (block_id, def) in world.block_map.iter() {
                    let item_color = if let Some([r, g, b]) = def.color_tint {
                        Color::srgb(r, g, b)
                    } else {
                        Color::WHITE
                    };

                    let resolved_texture_path = resolve_block_texture_path(&def.top_texture);

                    parent
                        .spawn((
                            Button,
                            CreativeSlotUi(block_id.clone()),
                            Node {
                                width: Val::Px(70.0),
                                height: Val::Px(70.0),
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::Center,
                                row_gap: Val::Px(4.0),
                                padding: UiRect::all(Val::Px(4.0)),
                                ..default()
                            },
                            BackgroundColor(NORMAL_BUTTON),
                            BorderRadius::all(Val::Px(6.0)),
                        ))
                        .with_children(|slot| {
                            slot.spawn((
                                ImageNode {
                                    image: asset_server.load(resolved_texture_path),
                                    color: item_color,
                                    ..default()
                                },
                                Node {
                                    width: Val::Px(32.0),
                                    height: Val::Px(32.0),
                                    ..default()
                                },
                            ));

                            slot.spawn((
                                Text::new(&def.name),
                                TextFont { font_size: 10.0, ..default() },
                                TextColor(Color::WHITE),
                            ));
                        });
                }
            });
            *populated = true;
        }
    }
}

fn creative_slot_click_system(
    interaction_query: Query<(&Interaction, &CreativeSlotUi), (Changed<Interaction>, With<Button>)>,
    mut hotbar: ResMut<HotbarSelection>,
) {
    for (interaction, slot) in interaction_query.iter() {
        if *interaction == Interaction::Pressed {
            let active = hotbar.selected_slot;
            hotbar.slots[active] = Some(slot.0.clone());
        }
    }
}

fn button_interaction_system(
    mut interaction_query: Query<
        (&Interaction, &mut BackgroundColor, &UiButtonAction),
        (Changed<Interaction>, With<Button>),
    >,
    mut fps_query: Query<&mut Visibility, With<FpsText>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut exit_events: EventWriter<AppExit>,
    mut windows: Query<&mut Window>,
) {
    for (interaction, mut bg_color, action) in interaction_query.iter_mut() {
        match *interaction {
            Interaction::Pressed => {
                *bg_color = PRESSED_BUTTON.into();

                match action {
                    UiButtonAction::Resume => {
                        next_state.set(GameState::Playing);
                        if let Ok(mut window) = windows.get_single_mut() {
                            window.cursor_options.grab_mode = CursorGrabMode::Locked;
                            window.cursor_options.visible = false;
                        }
                    }
                    UiButtonAction::OpenSettings => {
                        next_state.set(GameState::Settings);
                    }
                    UiButtonAction::BackToPause => {
                        next_state.set(GameState::Paused);
                    }
                    UiButtonAction::ToggleFps => {
                        for mut vis in fps_query.iter_mut() {
                            *vis = match *vis {
                                Visibility::Hidden => Visibility::Visible,
                                _ => Visibility::Hidden,
                            };
                        }
                    }
                    UiButtonAction::Quit => {
                        exit_events.send(AppExit::Success);
                    }
                }
            }
            Interaction::Hovered => {
                *bg_color = HOVERED_BUTTON.into();
            }
            Interaction::None => {
                *bg_color = NORMAL_BUTTON.into();
            }
        }
    }
}

fn update_fps_system(time: Res<Time>, mut query: Query<(&mut Text, &Visibility), With<FpsText>>) {
    for (mut text, visibility) in query.iter_mut() {
        if *visibility != Visibility::Hidden {
            let delta = time.delta_secs();
            if delta > 0.0 {
                let fps = (1.0 / delta).round() as u32;
                **text = format!("FPS: {}", fps);
            }
        }
    }
}

fn update_debug_overlay_system(
    time: Res<Time>,
    player_query: Query<(&Transform, &Player)>,
    mut debug_query: Query<(&mut Text, &Visibility), With<DebugOverlayText>>,
) {
    for (mut text, visibility) in debug_query.iter_mut() {
        if *visibility != Visibility::Hidden {
            if let Ok((transform, player)) = player_query.get_single() {
                let pos = transform.translation;
                let delta = time.delta_secs();
                let fps = if delta > 0.0 { (1.0 / delta).round() as u32 } else { 0 };

                **text = format!(
                    "--- DEBUG OVERLAY (F3) ---\n\
                    FPS: {}\n\
                    Position: X: {:.2}, Y: {:.2}, Z: {:.2}\n\
                    Chunk Coords: [{}, {}]\n\
                    Facing (Pitch/Yaw): {:.2} / {:.2}\n\
                    Grounded: {}",
                    fps,
                    pos.x, pos.y, pos.z,
                    (pos.x / 16.0).floor() as i32, (pos.z / 16.0).floor() as i32,
                    player.pitch, player.yaw,
                    player.is_grounded
                );
            }
        }
    }
}

fn toggle_debug_overlay_system(
    key_input: Res<ButtonInput<KeyCode>>,
    mut query: Query<&mut Visibility, With<DebugOverlayText>>,
) {
    if key_input.just_pressed(KeyCode::F3) {
        for mut visibility in query.iter_mut() {
            *visibility = match *visibility {
                Visibility::Hidden => Visibility::Visible,
                _ => Visibility::Hidden,
            };
        }
    }
}

fn toggle_pause_and_inventory_system(
    key_input: Res<ButtonInput<KeyCode>>,
    current_state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut windows: Query<&mut Window>,
) {
    if let Ok(mut window) = windows.get_single_mut() {
        if key_input.just_pressed(KeyCode::KeyE) {
            match current_state.get() {
                GameState::Playing => {
                    next_state.set(GameState::CreativeMenu);
                    window.cursor_options.grab_mode = CursorGrabMode::None;
                    window.cursor_options.visible = true;
                }
                GameState::CreativeMenu => {
                    next_state.set(GameState::Playing);
                    window.cursor_options.grab_mode = CursorGrabMode::Locked;
                    window.cursor_options.visible = false;
                }
                _ => {}
            }
        }

        if key_input.just_pressed(KeyCode::KeyP) || key_input.just_pressed(KeyCode::Escape) {
            match current_state.get() {
                GameState::Playing => {
                    next_state.set(GameState::Paused);
                    window.cursor_options.grab_mode = CursorGrabMode::None;
                    window.cursor_options.visible = true;
                }
                GameState::Paused | GameState::Settings | GameState::CreativeMenu => {
                    next_state.set(GameState::Playing);
                    window.cursor_options.grab_mode = CursorGrabMode::Locked;
                    window.cursor_options.visible = false;
                }
            }
        }
    }
}

fn sync_menu_visibility_system(
    state: Res<State<GameState>>,
    mut pause_query: Query<&mut Visibility, (With<PauseMenuRoot>, Without<SettingsMenuRoot>, Without<CreativeMenuRoot>)>,
    mut settings_query: Query<&mut Visibility, (With<SettingsMenuRoot>, Without<PauseMenuRoot>, Without<CreativeMenuRoot>)>,
    mut creative_query: Query<&mut Visibility, (With<CreativeMenuRoot>, Without<PauseMenuRoot>, Without<SettingsMenuRoot>)>,
) {
    if state.is_changed() {
        if let Ok(mut pause_vis) = pause_query.get_single_mut() {
            *pause_vis = match state.get() {
                GameState::Paused => Visibility::Visible,
                _ => Visibility::Hidden,
            };
        }

        if let Ok(mut settings_vis) = settings_query.get_single_mut() {
            *settings_vis = match state.get() {
                GameState::Settings => Visibility::Visible,
                _ => Visibility::Hidden,
            };
        }

        if let Ok(mut creative_vis) = creative_query.get_single_mut() {
            *creative_vis = match state.get() {
                GameState::CreativeMenu => Visibility::Visible,
                _ => Visibility::Hidden,
            };
        }
    }
}