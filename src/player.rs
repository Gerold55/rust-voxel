use bevy::{
    core_pipeline::{bloom::Bloom, tonemapping::Tonemapping},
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
    pub jump_buffer: f32,
    pub coyote_timer: f32,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            velocity: Vec3::ZERO,
            pitch: -0.3,
            yaw: 0.0,
            is_grounded: false,
            initialized_spawn: false,
            jump_buffer: 0.0,
            coyote_timer: 0.0,
        }
    }
}

// ==========================================
// TUNED SPEED & PHYSICS CONSTANTS
// ==========================================
const PLAYER_HEIGHT: f32 = 1.8;
const EYE_HEIGHT: f32 = 1.62;
const PLAYER_RADIUS: f32 = 0.3;  
const STEP_HEIGHT: f32 = 0.6;    

const GRAVITY: f32 = -36.0;       
const JUMP_IMPULSE: f32 = 9.4;    
const WALK_SPEED: f32 = 7.5;     
const SPRINT_SPEED: f32 = 11.5;  

fn spawn_player(mut commands: Commands) {
    let start_pos = Vec3::new(8.5, 120.0, 8.5);

    commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            far: 1000.0,
            ..default()
        }),
        Camera {
            hdr: true,
            ..default()
        },
        Tonemapping::TonyMcMapface,
        Bloom {
            intensity: 0.15,
            ..default()
        },
        Player::default(),
        Transform::from_translation(start_pos + Vec3::Y * EYE_HEIGHT),
        DistanceFog {
            color: Color::srgb(0.02, 0.02, 0.08), // Dynamic update target for day/night cycle
            falloff: FogFalloff::Linear {
                start: 48.0,
                end: 112.0,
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
    let dt = time.delta_secs().min(0.05);
    if dt <= 0.0 {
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

            for y in (0..CHUNK_Y as i32).rev() {
                if world.is_solid(px, y, pz) {
                    transform.translation.y = (y + 1) as f32 + EYE_HEIGHT + 0.01;
                    player.velocity = Vec3::ZERO;
                    player.is_grounded = true;
                    player.initialized_spawn = true;
                    break;
                }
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

        if keyboard_input.just_pressed(KeyCode::Space) {
            player.jump_buffer = 0.12;
        } else {
            player.jump_buffer = (player.jump_buffer - dt).max(0.0);
        }

        if player.is_grounded {
            player.coyote_timer = 0.08;
        } else {
            player.coyote_timer = (player.coyote_timer - dt).max(0.0);
        }

        if player.jump_buffer > 0.0 && player.coyote_timer > 0.0 {
            player.velocity.y = JUMP_IMPULSE;
            player.is_grounded = false;
            player.coyote_timer = 0.0;
            player.jump_buffer = 0.0;

            if is_sprinting && input_dir.dot(flat_forward) > 0.5 {
                player.velocity.x += flat_forward.x * 2.0;
                player.velocity.z += flat_forward.z * 2.0;
            }
        }

        if player.is_grounded {
            if input_dir != Vec3::ZERO {
                let accel = 250.0 * dt;
                player.velocity.x = move_towards(player.velocity.x, input_dir.x * target_speed, accel);
                player.velocity.z = move_towards(player.velocity.z, input_dir.z * target_speed, accel);
            } else {
                let friction = (0.000001f32).powf(dt);
                player.velocity.x *= friction;
                player.velocity.z *= friction;
            }
        } else {
            if input_dir != Vec3::ZERO {
                let air_accel = 60.0 * dt;
                player.velocity.x += input_dir.x * air_accel;
                player.velocity.z += input_dir.z * air_accel;

                let horiz_speed = Vec2::new(player.velocity.x, player.velocity.z).length();
                if horiz_speed > target_speed {
                    let scale = target_speed / horiz_speed;
                    player.velocity.x *= scale;
                    player.velocity.z *= scale;
                }
            } else {
                let air_drag = (0.1f32).powf(dt);
                player.velocity.x *= air_drag;
                player.velocity.z *= air_drag;
            }
        }

        player.velocity.y += GRAVITY * dt;

        let current_feet_pos = transform.translation - Vec3::Y * EYE_HEIGHT;
        let desired_movement = player.velocity * dt;

        let (new_feet_pos, actual_movement, is_grounded) = move_player_aabb(
            current_feet_pos,
            desired_movement,
            player.is_grounded,
            player.velocity.y,
            &world,
        );

        if (actual_movement.x - desired_movement.x).abs() > 0.0001 {
            player.velocity.x = 0.0;
        }
        if (actual_movement.z - desired_movement.z).abs() > 0.0001 {
            player.velocity.z = 0.0;
        }
        if desired_movement.y > 0.0 && actual_movement.y < desired_movement.y - 0.0001 {
            player.velocity.y = 0.0;
        } else if desired_movement.y < 0.0 && is_grounded {
            player.velocity.y = 0.0;
        }

        player.is_grounded = is_grounded;
        transform.translation = new_feet_pos + Vec3::Y * EYE_HEIGHT;
    }
}

#[derive(Clone, Copy, Debug)]
struct PlayerAabb {
    min: Vec3,
    max: Vec3,
}

impl PlayerAabb {
    fn new(feet_pos: Vec3, radius: f32, height: f32) -> Self {
        Self {
            min: Vec3::new(feet_pos.x - radius, feet_pos.y, feet_pos.z - radius),
            max: Vec3::new(feet_pos.x + radius, feet_pos.y + height, feet_pos.z + radius),
        }
    }

    fn offset(&self, movement: Vec3) -> Self {
        Self {
            min: self.min + movement,
            max: self.max + movement,
        }
    }

    fn clip_x(&self, obstacle: &PlayerAabb, mut dx: f32) -> f32 {
        if self.min.y >= obstacle.max.y || self.max.y <= obstacle.min.y { return dx; }
        if self.min.z >= obstacle.max.z || self.max.z <= obstacle.min.z { return dx; }

        if dx > 0.0 && self.max.x <= obstacle.min.x {
            let max_dx = obstacle.min.x - self.max.x;
            if max_dx < dx { dx = max_dx; }
        } else if dx < 0.0 && self.min.x >= obstacle.max.x {
            let max_dx = obstacle.max.x - self.min.x;
            if max_dx > dx { dx = max_dx; }
        }
        dx
    }

    fn clip_y(&self, obstacle: &PlayerAabb, mut dy: f32) -> f32 {
        if self.min.x >= obstacle.max.x || self.max.x <= obstacle.min.x { return dy; }
        if self.min.z >= obstacle.max.z || self.max.z <= obstacle.min.z { return dy; }

        if dy > 0.0 && self.max.y <= obstacle.min.y {
            let max_dy = obstacle.min.y - self.max.y;
            if max_dy < dy { dy = max_dy; }
        } else if dy < 0.0 && self.min.y >= obstacle.max.y {
            let max_dy = obstacle.max.y - self.min.y;
            if max_dy > dy { dy = max_dy; }
        }
        dy
    }

    fn clip_z(&self, obstacle: &PlayerAabb, mut dz: f32) -> f32 {
        if self.min.x >= obstacle.max.x || self.max.x <= obstacle.min.x { return dz; }
        if self.min.y >= obstacle.max.y || self.max.y <= obstacle.min.y { return dz; }

        if dz > 0.0 && self.max.z <= obstacle.min.z {
            let max_dz = obstacle.min.z - self.max.z;
            if max_dz < dz { dz = max_dz; }
        } else if dz < 0.0 && self.min.z >= obstacle.max.z {
            let max_dz = obstacle.max.z - self.min.z;
            if max_dz > dz { dz = max_dz; }
        }
        dz
    }
}

fn get_surrounding_block_aabbs(world: &ChunkWorld, box_to_check: &PlayerAabb) -> Vec<PlayerAabb> {
    let min_x = (box_to_check.min.x - 1.0).floor() as i32;
    let max_x = (box_to_check.max.x + 1.0).ceil() as i32;
    let min_y = (box_to_check.min.y - 1.0).floor() as i32;
    let max_y = (box_to_check.max.y + 1.0).ceil() as i32;
    let min_z = (box_to_check.min.z - 1.0).floor() as i32;
    let max_z = (box_to_check.max.z + 1.0).ceil() as i32;

    let mut aabbs = Vec::new();
    for x in min_x..=max_x {
        for y in min_y..=max_y {
            for z in min_z..=max_z {
                if world.is_solid(x, y, z) {
                    aabbs.push(PlayerAabb {
                        min: Vec3::new(x as f32, y as f32, z as f32),
                        max: Vec3::new(x as f32 + 1.0, y as f32 + 1.0, z as f32 + 1.0),
                    });
                }
            }
        }
    }
    aabbs
}

fn move_player_aabb(
    start_feet_pos: Vec3,
    desired_move: Vec3,
    was_grounded: bool,
    y_velocity: f32,
    world: &ChunkWorld,
) -> (Vec3, Vec3, bool) {
    let player_box = PlayerAabb::new(start_feet_pos, PLAYER_RADIUS, PLAYER_HEIGHT);

    let expanded_box = PlayerAabb {
        min: player_box.min.min(player_box.min + desired_move - Vec3::Y * STEP_HEIGHT),
        max: player_box.max.max(player_box.max + desired_move + Vec3::Y * STEP_HEIGHT),
    };

    let obstacles = get_surrounding_block_aabbs(world, &expanded_box);

    let (normal_box, normal_moved) = do_collide_and_move(&player_box, desired_move, &obstacles);

    let horiz_dist_normal_sq = normal_moved.x * normal_moved.x + normal_moved.z * normal_moved.z;
    let original_horiz_dist_sq = desired_move.x * desired_move.x + desired_move.z * desired_move.z;

    let mut final_box = normal_box;
    let mut final_moved = normal_moved;

    let is_rising = y_velocity > 0.001;
    if was_grounded && !is_rising && horiz_dist_normal_sq < original_horiz_dist_sq {
        let mut step_dy = STEP_HEIGHT;
        for obs in &obstacles {
            step_dy = player_box.clip_y(obs, step_dy);
        }
        let stepped_up_box = player_box.offset(Vec3::new(0.0, step_dy, 0.0));

        let horiz_move = Vec3::new(desired_move.x, 0.0, desired_move.z);
        let (stepped_horiz_box, stepped_horiz_moved) = do_collide_and_move_xz(&stepped_up_box, horiz_move, &obstacles);

        let mut step_down_dy = -step_dy + desired_move.y;
        for obs in &obstacles {
            step_down_dy = stepped_horiz_box.clip_y(obs, step_down_dy);
        }
        let stepped_final_box = stepped_horiz_box.offset(Vec3::new(0.0, step_down_dy, 0.0));

        let horiz_dist_stepped_sq = stepped_horiz_moved.x * stepped_horiz_moved.x + stepped_horiz_moved.z * stepped_horiz_moved.z;

        if horiz_dist_stepped_sq > horiz_dist_normal_sq {
            final_box = stepped_final_box;
            final_moved = Vec3::new(
                stepped_horiz_moved.x,
                step_dy + step_down_dy,
                stepped_horiz_moved.z,
            );
        }
    }

    let is_grounded = desired_move.y < 0.0 && final_moved.y > desired_move.y;

    let final_feet_pos = Vec3::new(
        final_box.min.x + PLAYER_RADIUS,
        final_box.min.y,
        final_box.min.z + PLAYER_RADIUS,
    );

    (final_feet_pos, final_moved, is_grounded)
}

fn do_collide_and_move(box_start: &PlayerAabb, move_vec: Vec3, obstacles: &[PlayerAabb]) -> (PlayerAabb, Vec3) {
    let mut dy = move_vec.y;
    for obs in obstacles {
        dy = box_start.clip_y(obs, dy);
    }
    let box_y = box_start.offset(Vec3::new(0.0, dy, 0.0));

    let mut dx = move_vec.x;
    for obs in obstacles {
        dx = box_y.clip_x(obs, dx);
    }
    let box_x = box_y.offset(Vec3::new(dx, 0.0, 0.0));

    let mut dz = move_vec.z;
    for obs in obstacles {
        dz = box_x.clip_z(obs, dz);
    }
    let box_z = box_x.offset(Vec3::new(0.0, 0.0, dz));

    (box_z, Vec3::new(dx, dy, dz))
}

fn do_collide_and_move_xz(box_start: &PlayerAabb, move_vec: Vec3, obstacles: &[PlayerAabb]) -> (PlayerAabb, Vec3) {
    let mut dx = move_vec.x;
    for obs in obstacles {
        dx = box_start.clip_x(obs, dx);
    }
    let box_x = box_start.offset(Vec3::new(dx, 0.0, 0.0));

    let mut dz = move_vec.z;
    for obs in obstacles {
        dz = box_x.clip_z(obs, dz);
    }
    let box_z = box_x.offset(Vec3::new(0.0, 0.0, dz));

    (box_z, Vec3::new(dx, 0.0, dz))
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