//! Single-threaded WebAssembly adapter. JS copies a frame before calling Rust again.
#[path = "../src/game/mod.rs"]
mod game;
#[path = "../src/rng.rs"]
mod rng;

use game::{frame, Game};
use std::cell::RefCell;

#[derive(Clone, Copy, PartialEq)]
enum KeyCode {
    KeyW,
    KeyA,
    KeyS,
    KeyD,
    ArrowUp,
    ArrowLeft,
    ArrowDown,
    ArrowRight,
    ShiftLeft,
    Space,
    KeyM,
    KeyN,
    KeyR,
    KeyJ,
    KeyB,
    KeyT,
    KeyV,
}
use KeyCode::*;
const KEYS: &[KeyCode] = &[
    KeyW, KeyA, KeyS, KeyD, ArrowUp, ArrowLeft, ArrowDown, ArrowRight, ShiftLeft, Space, KeyM, KeyN, KeyR, KeyJ, KeyB, KeyT, KeyV,
];

thread_local! {
    static GAME: RefCell<Game> = RefCell::new(Game::default());
    static FRAME: RefCell<frame::Uniforms> = RefCell::new(frame::EMPTY);
    static SUPPORT: std::cell::Cell<game::clouds::Support> = const { std::cell::Cell::new(game::clouds::FULL) };
    static CLOUD: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static TILE: Vec<u8> = game::glaze::tile();
    static SHADER: String = format!("{}\n{}", include_str!("../src/gpu/screen.wgsl"), frame::shader());
}

// JS copies the sparse file in and uploads the decoded volume once.
#[no_mangle]
pub fn cloud_input(len: usize) -> *mut u8 {
    CLOUD.with_borrow_mut(|data| {
        data.resize(len, 0);
        data.as_mut_ptr()
    })
}

#[no_mangle]
pub fn cloud_decode() -> *const u8 {
    CLOUD.with_borrow_mut(|data| {
        let Some((volume, support)) = game::clouds::unpack(data) else { return std::ptr::null() };
        SUPPORT.set(support);
        *data = volume;
        data.as_ptr()
    })
}

#[no_mangle]
pub fn cloud_release() {
    CLOUD.with_borrow_mut(|data| *data = Vec::new());
}

#[no_mangle]
pub fn field_ptr() -> *mut u8 {
    game::gallery::FIELD.with_borrow_mut(|v| v.as_mut_ptr())
}
#[no_mangle]
pub fn field_size() -> usize {
    game::gallery::SIZE
}

#[no_mangle]
pub fn tile_ptr() -> *const u8 {
    TILE.with(|tile| tile.as_ptr())
}
#[no_mangle]
pub fn tile_size() -> u32 {
    game::glaze::SIDE
}
#[no_mangle]
pub fn tile_levels() -> u32 {
    game::glaze::LEVELS
}
#[no_mangle]
pub fn subject() -> usize {
    GAME.with_borrow(|g| g.subject)
}
#[no_mangle]
pub fn field_count() -> usize {
    game::gallery::MODELS
}
#[no_mangle]
pub fn textured() -> bool {
    GAME.with_borrow(|g| g.textured)
}

#[no_mangle]
pub fn shader() -> *const u8 {
    SHADER.with(|s| s.as_ptr())
}
#[no_mangle]
pub fn shader_len() -> usize {
    SHADER.with(|s| s.len())
}
#[no_mangle]
pub fn frame_len() -> usize {
    std::mem::size_of::<frame::Uniforms>()
}

#[no_mangle]
pub fn draw(dt: f32, width: u32, height: u32) -> *const frame::Uniforms {
    GAME.with_borrow_mut(|g| {
        g.advance(dt);
        FRAME.with(|buf| {
            *buf.borrow_mut() = g.uniforms(width.max(1), height.max(1), &SUPPORT.get());
            buf.as_ptr()
        })
    })
}

#[no_mangle]
pub fn set_balls(count: usize) {
    GAME.with_borrow_mut(|g| g.set_balls(count));
}

#[no_mangle]
pub fn set_bounces(count: u32) {
    GAME.with_borrow_mut(|g| g.set_bounces(count));
}

#[no_mangle]
pub fn key(index: usize, down: bool) {
    if let Some(&key) = KEYS.get(index) {
        GAME.with_borrow_mut(|g| g.key(key, down));
    }
}

#[no_mangle]
pub fn release() {
    GAME.with_borrow_mut(Game::release);
}
#[no_mangle]
pub fn secondary_limit() -> u32 {
    GAME.with_borrow(|g| g.secondary_limit)
}
#[no_mangle]
pub fn score() -> usize {
    GAME.with_borrow(Game::score)
}
#[no_mangle]
pub fn look(dx: f64, dy: f64) {
    GAME.with_borrow_mut(|g| {
        if !g.panel.open {
            g.look((dx, dy))
        }
    });
}
#[no_mangle]
pub fn panel(open: bool) {
    GAME.with_borrow_mut(|g| {
        g.release();
        g.panel.open = open;
    });
}
#[no_mangle]
pub fn pointer(x: f32, y: f32, button: i32) -> bool {
    GAME.with_borrow_mut(|g| {
        if g.panel.open {
            g.cursor(x, y, 768);
            if button >= 0 {
                g.click(button != 0);
            }
        }
        g.panel.open
    })
}
