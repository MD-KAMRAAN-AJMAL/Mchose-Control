//! MCHOSE receiver macro table codec.
//!
//! This layout matches the directory/name/event encoding in the current M HUB
//! bundle and is also used by the UT98/G98 Linux driver. G75 Pro receiver write
//! persistence is still being verified against the physical device.

const CAPACITY: usize = 512;
const ENTRY_SIZE: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MacroEventKind {
    Key,
    Mouse,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MacroEvent {
    pub(crate) kind: MacroEventKind,
    pub(crate) usage: u8,
    pub(crate) pressed: bool,
    pub(crate) delay_ms: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MacroSequence {
    pub(crate) name: String,
    pub(crate) events: Vec<MacroEvent>,
}

pub(crate) fn encode_macro_table(macros: &[MacroSequence]) -> Result<Vec<u8>, String> {
    if macros.is_empty() {
        return Ok(vec![0; ENTRY_SIZE]);
    }
    let mut bodies = Vec::with_capacity(macros.len());
    for sequence in macros {
        let name = sequence.name.as_bytes();
        if !(2..=15).contains(&name.len()) {
            return Err(format!(
                "Macro name '{}' must be 2–15 UTF-8 bytes.",
                sequence.name
            ));
        }
        let mut body = Vec::with_capacity(1 + name.len() + sequence.events.len() * ENTRY_SIZE);
        body.push(name.len() as u8);
        body.extend_from_slice(name);
        for event in &sequence.events {
            if event.delay_ms > 0x7ffff {
                return Err("Macro event delay exceeds the 19-bit device limit.".into());
            }
            let event_type = match event.kind {
                MacroEventKind::Key => u8::from(is_extended_usage(event.usage)),
                MacroEventKind::Mouse => 2,
            };
            body.push(
                (u8::from(!event.pressed) << 7)
                    | (event_type << 4)
                    | ((event.delay_ms >> 16) as u8 & 0x07),
            );
            body.push((event.delay_ms >> 8) as u8);
            body.push(event.delay_ms as u8);
            body.push(event.usage);
        }
        bodies.push(body);
    }

    let directory_size = bodies.len() * ENTRY_SIZE;
    let size = directory_size + bodies.iter().map(Vec::len).sum::<usize>();
    if size > CAPACITY {
        return Err(format!(
            "Encoded macros need {size} bytes; receiver capacity is {CAPACITY}."
        ));
    }

    let mut output = vec![0u8; directory_size];
    let mut address = directory_size;
    for (index, body) in bodies.iter().enumerate() {
        let offset = index * ENTRY_SIZE;
        output[offset..offset + 2].copy_from_slice(&(address as u16).to_le_bytes());
        output[offset + 2..offset + 4].copy_from_slice(&(body.len() as u16).to_le_bytes());
        address += body.len();
    }
    for body in bodies {
        output.extend_from_slice(&body);
    }
    Ok(output)
}

pub(crate) fn decode_macro_table(raw: &[u8]) -> Result<Vec<MacroSequence>, String> {
    if raw.len() < CAPACITY {
        return Err(format!(
            "Macro table is {} bytes; expected at least {CAPACITY}.",
            raw.len()
        ));
    }
    if raw[..2] == [0, 0] {
        return Ok(Vec::new());
    }
    let directory_size = u16::from_le_bytes([raw[0], raw[1]]) as usize;
    if !directory_size.is_multiple_of(ENTRY_SIZE) || directory_size > CAPACITY {
        return Err("Macro table directory header is invalid.".into());
    }
    let count = directory_size / ENTRY_SIZE;
    let mut expected_address = directory_size;
    let mut sequences = Vec::with_capacity(count);
    for index in 0..count {
        let offset = index * ENTRY_SIZE;
        let address = u16::from_le_bytes([raw[offset], raw[offset + 1]]) as usize;
        let length = u16::from_le_bytes([raw[offset + 2], raw[offset + 3]]) as usize;
        if address != expected_address || length == 0 || address + length > CAPACITY {
            return Err(format!("Macro directory entry {index} is invalid."));
        }
        let name_len = raw[address] as usize;
        if name_len < 2
            || 1 + name_len > length
            || !(length - 1 - name_len).is_multiple_of(ENTRY_SIZE)
        {
            return Err(format!(
                "Macro entry {index} has an invalid name or event length."
            ));
        }
        let name = std::str::from_utf8(&raw[address + 1..address + 1 + name_len])
            .map_err(|_| format!("Macro entry {index} name is not valid UTF-8."))?
            .to_owned();
        let mut events = Vec::with_capacity((length - 1 - name_len) / ENTRY_SIZE);
        for bytes in raw[address + 1 + name_len..address + length]
            .as_chunks::<ENTRY_SIZE>()
            .0
        {
            let event_type = (bytes[0] >> 4) & 0x07;
            if event_type > 2 {
                return Err(format!(
                    "Macro entry {index} contains an unsupported event."
                ));
            }
            events.push(MacroEvent {
                kind: if event_type == 2 {
                    MacroEventKind::Mouse
                } else {
                    MacroEventKind::Key
                },
                usage: bytes[3],
                pressed: bytes[0] & 0x80 == 0,
                delay_ms: (u32::from(bytes[0] & 0x07) << 16)
                    | (u32::from(bytes[1]) << 8)
                    | u32::from(bytes[2]),
            });
        }
        sequences.push(MacroSequence { name, events });
        expected_address = address + length;
    }
    Ok(sequences)
}

fn is_extended_usage(usage: u8) -> bool {
    usage > 69 && !matches!(usage, 70..=99)
}
