mod audio;
mod keyboard;
mod music_sync;
mod receiver;

pub(crate) use audio::{EqualizerColor, MusicStyle, MusicSyncOptions};
pub(crate) use keyboard::{
    KeyboardService, KeyboardSnapshot, PerfOp, SecondarySnapshot, SnapshotPatch, coalesce_perf_ops,
    lighting_capabilities,
};
pub(crate) use music_sync::{
    MUSIC_SYNC_WIRED_ONLY_MESSAGE, MusicSyncProgressSnapshot, MusicSyncSession,
    active_music_sync_restore_pending, music_sync_diagnostic_test, request_stop_active_music_sync,
    start_music_sync, stop_active_music_sync_blocking,
};
pub(crate) use receiver::{
    capture_receiver_key_batch, capture_receiver_key_usage,
    read_key_layers as read_receiver_key_layers, read_link_state as read_receiver_link_state,
    read_macro_raw as read_receiver_macro_raw, read_receiver_signature, read_state_summary,
    test_macro_playback as test_receiver_macro_playback, test_receiver_key_slot,
    test_receiver_key_sync, test_receiver_light_visible, test_receiver_parity_ops,
    test_receiver_rgb_visible,
};
pub(crate) mod local_library;
