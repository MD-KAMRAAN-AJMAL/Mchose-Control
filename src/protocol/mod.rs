mod keyboard;
mod mhub;

pub(crate) use keyboard::{
    read_vendor_block, send_key_layer_block, send_lighting_block, send_performance_block,
    send_rgb_block,
};
pub(crate) use mhub::read_command as read_mhub_command;

pub(crate) const PERFORMANCE_READ: [u8; 7] = [0x84, 0, 0, 1, 0, 0x80, 0];
pub(crate) const LIGHTING_READ: [u8; 7] = [0x8a, 0, 0, 1, 0, 0, 2];
