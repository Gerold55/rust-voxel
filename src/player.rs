use bevy::{
    input::mouse::MouseMotion,
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
    window::CursorGrabMode,
};
use crate::{block::{ChunkPos, ChunkWorld, CHUNK_Y}, ui::{GameState, HotbarSelection}};

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_crosshair)
            .add_systems(PostStartup, spawn_player)
            .add_systems(
                Update,
                (
                    camera_movement_system,
                    block_interaction_system,
                    cursor_grab_system,
                )
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

#[derive(Component)]
pub struct Player {
    pub velocity: Vec3,
    pub pitch: f32,
    pub yaw: f32,
    pub is_grounded: bool,
    pub initialized_spawn: bool,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            velocity: Vec3::ZERO,
            pitch: -0.3,
            yaw: 0.0,
            is_grounded: false,
            initialized_spawn: false,
        }
    }
}

const PLAYER_HEIGHT: f32 = 1.8;
const EYE_HEIGHT: f32 = 1.62;
const PLAYER_RADIUS: f32 = 0.3;

const GRAVITY: f32 = -32.0;
const JUMP_IMPULSE: f32 = 9.0;
const WALK_SPEED: f32 = 4.317;
const SPRINT_SPEED: f32 = 5.612;

fn spawn_player(mut commands: Commands) {
    let start_pos = Vec3::new(8.5, 120.0, 8.5);

    commands.spawn((
        Camera3d::default(),
        Player::default(),
        Transform::from_translation(start_pos + Vec3::Y * EYE_HEIGHT),
        // Distance Fog attached to player camera to blend chunk pop-in into sky
        DistanceFog {
            color: Color::srgb(0.45, 0.70, 1.0), // Matches sky ClearColor in main.rs
            falloff: FogFalloff::Linear {
                start: 64.0,  // Fog begins 4 chunks away
                end: 112.0,   // Full solid fog coverage 7 chunks away
            },
            ..default()
        },
    ));
}

fn spawn_crosshair(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands
        .spawn(Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|parent| {
            parent.spawn((
                ImageNode::new(asset_server.load("crosshair.png")),
                Node {
                    width: Val::Px(16.0),
                    height: Val::Px(16.0),
                    ..default()
                },
            ));
        });
}

fn camera_movement_system(
    time: Res<Time>,
    keyboard_input: Res<ButtonInput<KeyCode>>,
    mut mouse_motion: EventReader<MouseMotion>,
    world: Res<ChunkWorld>,
    mut query: Query<(&mut Transform, &mut Player)>,
) {
    let delta_time = time.delta_secs();
    if delta_time <= 0.0 {
        return;
    }

    for (mut transform, mut player) in query.iter_mut() {
        for ev in mouse_motion.read() {
            player.yaw -= ev.delta.x * 0.0022;
            player.pitch -= ev.delta.y * 0.0022;
            player.pitch = player.pitch.clamp(-1.54, 1.54);
        }

        transform.rotation = Quat::from_axis_angle(Vec3::Y, player.yaw)
            * Quat::from_axis_angle(Vec3::X, player.pitch);

        let chunk_x = (transform.translation.x / 16.0).floor() as i32;
        let chunk_z = (transform.translation.z / 16.0).floor() as i32;

        if !world.chunks.contains_key(&ChunkPos { x: chunk_x, z: chunk_z }) {
            player.velocity = Vec3::ZERO;
            continue;
        }

        if !player.initialized_spawn {
            let px = transform.translation.x.floor() as i32;
            let pz = transform.translation.z.floor() as i32;

            let mut found_surface = false;
            for y in (0..CHUNK_Y as i32).rev() {
                if world.is_solid(px, y, pz) {
                    transform.translation.y = (y + 1) as f32 + 0.01 + EYE_HEIGHT;
                    player.velocity = Vec3::ZERO;
                    player.is_grounded = true;
                    found_surface = true;
                    break;
                }
            }

            if found_surface {
                player.initialized_spawn = true;
            }
        }

        let yaw_sin = player.yaw.sin();
        let yaw_cos = player.yaw.cos();

        let flat_forward = Vec3::new(-yaw_sin, 0.0, -yaw_cos).normalize_or_zero();
        let flat_right = Vec3::new(yaw_cos, 0.0, -yaw_sin).normalize_or_zero();

        let mut input_dir = Vec3::ZERO;
        if keyboard_input.pressed(KeyCode::KeyW) { input_dir += flat_forward; }
        if keyboard_input.pressed(KeyCode::KeyS) { input_dir -= flat_forward; }
        if keyboard_input.pressed(KeyCode::KeyD) { input_dir += flat_right; }
        if keyboard_input.pressed(KeyCode::KeyA) { input_dir -= flat_right; }

        if input_dir != Vec3::ZERO {
            input_dir = input_dir.normalize();
        }

        let is_sprinting = keyboard_input.pressed(KeyCode::ShiftLeft) || keyboard_input.pressed(KeyCode::ControlLeft);
        let target_speed = if is_sprinting { SPRINT_SPEED } else { WALK_SPEED };

        if player.is_grounded {
            if input_dir != Vec3::ZERO {
                let accel = 50.0 * delta_time;
                player.velocity.x = move_towards(player.velocity.x, input_dir.x * target_speed, accel);
                player.velocity.z = move_towards(player.velocity.z, input_dir.z * target_speed, accel);
            } else {
                let friction_factor = (0.00001f32).powf(delta_time);
                player.velocity.x *= friction_factor;
                player.velocity.z *= friction_factor;
            }
        } else {
            if input_dir != Vec3::ZERO {
                let air_accel = 12.0 * delta_time;
                player.velocity.x += input_dir.x * air_accel;
                player.velocity.z += input_dir.z * air_accel;

                let horiz_speed = Vec2::new(player.velocity.x, player.velocity.z).length();
                if horiz_speed > target_speed {
                    let scale = target_speed / horiz_speed;
                    player.velocity.x *= scale;
                    player.velocity.z *= scale;
                }
            } else {
                player.velocity.x *= (0.1f32).powf(delta_time);
                player.velocity.z *= (0.1f32).powf(delta_time);
            }
        }

        if player.is_grounded && keyboard_input.just_pressed(KeyCode::Space) {
            player.velocity.y = JUMP_IMPULSE;
            player.is_grounded = false;
        }

        player.velocity.y += GRAVITY * delta_time;

        let mut player_pos = transform.translation - Vec3::Y * EYE_HEIGHT;
        let old_feet_y = player_pos.y;

        player_pos.y += player.velocity.y * delta_time;
        let mut vy = player.velocity.y;
        let mut grounded = false;

        collide_y(&mut player_pos, old_feet_y, &mut vy, &mut grounded, &world);
        player.velocity.y = vy;
        player.is_grounded = grounded;

        player_pos.x += player.velocity.x * delta_time;
        collide_axis(&mut player_pos, &mut player.velocity.x, &world, 0);

        player_pos.z += player.velocity.z * delta_time;
        collide_axis(&mut player_pos, &mut player.velocity.z, &world, 2);

        transform.translation = player_pos + Vec3::Y * EYE_HEIGHT;
    }
}

fn block_interaction_system(
    mouse_button: Res<ButtonInput<MouseButton>>,
    mut world: ResMut<ChunkWorld>,
    mut gizmos: Gizmos,
    player_query: Query<&Transform, With<Player>>,
    hotbar: Res<HotbarSelection>,
) {
    if let Ok(player_transform) = player_query.get_single() {
        let ray_origin = player_transform.translation;
        let ray_dir = *player_transform.forward();

        let left_click = mouse_button.just_pressed(MouseButton::Left);
        let right_click = mouse_button.just_pressed(MouseButton::Right);

        if let Some((hit_pos, place_pos)) = raycast_voxel(ray_origin, ray_dir, 6.0, &world) {
            let center = Vec3::new(
                hit_pos.0 as f32 + 0.5,
                hit_pos.1 as f32 + 0.5,
                hit_pos.2 as f32 + 0.5,
            );
            gizmos.cuboid(
                Transform::from_translation(center).with_scale(Vec3::splat(1.002)),
                Color::BLACK,
            );

            if left_click {
                world.set_block(hit_pos.0, hit_pos.1, hit_pos.2, "air".to_string());
            } else if right_click {
                if let Some(ref block_to_place) = hotbar.slots[hotbar.selected_slot] {
                    world.set_block(place_pos.0, place_pos.1, place_pos.2, block_to_place.clone());
                }
            }
        }
    }
}

#[inline]
fn move_towards(current: f32, target: f32, max_delta: f32) -> f32 {
    if (target - current).abs() <= max_delta {
        target
    } else {
        current + (target - current).signum() * max_delta
    }
}

fn collide_axis(pos: &mut Vec3, vel: &mut f32, world: &ChunkWorld, axis: usize) {
    let min_x = (pos.x - PLAYER_RADIUS).floor() as i32;
    let max_x = (pos.x + PLAYER_RADIUS).floor() as i32;
    let min_y = (pos.y + 0.1).floor() as i32;
    let max_y = (pos.y + PLAYER_HEIGHT - 0.1).floor() as i32;
    let min_z = (pos.z - PLAYER_RADIUS).floor() as i32;
    let max_z = (pos.z + PLAYER_RADIUS).floor() as i32;

    for x in min_x..=max_x {
        for y in min_y..=max_y {
            for z in min_z..=max_z {
                if world.is_solid(x, y, z) {
                    if axis == 0 {
                        if *vel > 0.0 { pos.x = x as f32 - PLAYER_RADIUS - 0.001; }
                        else if *vel < 0.0 { pos.x = x as f32 + 1.0 + PLAYER_RADIUS + 0.001; }
                        *vel = 0.0;
                    } else if axis == 2 {
                        if *vel > 0.0 { pos.z = z as f32 - PLAYER_RADIUS - 0.001; }
                        else if *vel < 0.0 { pos.z = z as f32 + 1.0 + PLAYER_RADIUS + 0.001; }
                        *vel = 0.0;
                    }
                    return;
                }
            }
        }
    }
}

fn collide_y(
    pos: &mut Vec3,
    old_feet_y: f32,
    vel: &mut f32,
    is_grounded: &mut bool,
    world: &ChunkWorld,
) {
    let min_x = (pos.x - PLAYER_RADIUS + 0.01).floor() as i32;
    let max_x = (pos.x + PLAYER_RADIUS - 0.01).floor() as i32;
    let min_z = (pos.z - PLAYER_RADIUS + 0.01).floor() as i32;
    let max_z = (pos.z + PLAYER_RADIUS - 0.01).floor() as i32;

    *is_grounded = false;

    if *vel <= 0.0 {
        let start_y = old_feet_y.floor() as i32;
        let end_y = pos.y.floor() as i32;

        for check_y in (end_y..=start_y).rev() {
            let mut solid_found = false;
            for x in min_x..=max_x {
                for z in min_z..=max_z {
                    if world.is_solid(x, check_y, z) {
                        solid_found = true;
                        break;
                    }
                }
                if solid_found { break; }
            }

            if solid_found {
                pos.y = check_y as f32 + 1.0 + 0.0001;
                *vel = 0.0;
                *is_grounded = true;
                return;
            }
        }
    } else if *vel > 0.0 {
        let check_y = (pos.y + PLAYER_HEIGHT).floor() as i32;
        for x in min_x..=max_x {
            for z in min_z..=max_z {
                if world.is_solid(x, check_y, z) {
                    pos.y = check_y as f32 - PLAYER_HEIGHT - 0.001;
                    *vel = 0.0;
                    return;
                }
            }
        }
    }
}

fn raycast_voxel(
    origin: Vec3,
    direction: Vec3,
    max_dist: f32,
    world: &ChunkWorld,
) -> Option<((i32, i32, i32), (i32, i32, i32))> {
    let mut curr = origin;
    let step = direction.normalize() * 0.05;
    let mut prev_voxel = (
        origin.x.floor() as i32,
        origin.y.floor() as i32,
        origin.z.floor() as i32,
    );

    let mut dist = 0.0;
    while dist < max_dist {
        let vx = curr.x.floor() as i32;
        let vy = curr.y.floor() as i32;
        let vz = curr.z.floor() as i32;

        if vy >= 0 && vy < CHUNK_Y as i32 {
            if world.get_block(vx, vy, vz) != "air" {
                return Some(((vx, vy, vz), prev_voxel));
            }
        }

        prev_voxel = (vx, vy, vz);
        curr += step;
        dist += 0.05;
    }
    None
}

fn cursor_grab_system(
    mut windows: Query<&mut Window>,
    mouse_button: Res<ButtonInput<MouseButton>>,
) {
    if let Ok(mut window) = windows.get_single_mut() {
        if mouse_button.just_pressed(MouseButton::Left) {
            window.cursor_options.grab_mode = CursorGrabMode::Locked;
            window.cursor_options.visible = false;
        }
    }
}