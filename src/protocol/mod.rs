mod keyboard;
mod macro_table;
mod mhub;
mod receiver;

pub(crate) use keyboard::{
    read_vendor_block, read_vendor_macro_table, send_key_layer_block, send_lighting_block,
    send_macro_block, send_performance_block, send_rgb_block, send_rgb_block_streaming,
};
pub(crate) use macro_table::{
    MacroEvent, MacroEventKind, MacroSequence, decode_macro_table, encode_macro_table,
};
pub(crate) use mhub::read_command as read_mhub_command;
pub(crate) use receiver::{
    MACRO_READ_COMMAND as RECEIVER_MACRO_READ_COMMAND, MACRO_TABLE_LEN as RECEIVER_MACRO_TABLE_LEN,
    key_layer_read_request as receiver_key_layer_read_request,
    macro_key_record as receiver_macro_key_record,
    macro_table_read_request as receiver_macro_table_read_request,
    parse_packet as parse_receiver_packet, parse_packet_any as parse_receiver_packet_any,
    probe_key_layer_read_request as probe_receiver_key_layer_read_request,
    read_request as receiver_read_request, write_packets as receiver_write_packets,
};

pub(crate) const PERFORMANCE_READ: [u8; 7] = [0x84, 0, 0, 1, 0, 0x80, 0];
pub(crate) const LIGHTING_READ: [u8; 7] = [0x8a, 0, 0, 1, 0, 0, 2];
