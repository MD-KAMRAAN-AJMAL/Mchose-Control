//! Exact G75 Pro 75% physical key geometry and M HUB key-action catalogs.

#[derive(Clone, Copy)]
pub(crate) struct PhysicalKey {
    pub(crate) slot: usize,
    pub(crate) row: usize,
    pub(crate) label: &'static str,
    pub(crate) width: f32,
    pub(crate) margin_left: f32,
    pub(crate) is_modifier: bool,
    pub(crate) default_code: [u8; 4],
    pub(crate) default_fn_code: [u8; 4],
}

impl PhysicalKey {
    pub(crate) fn default_for_layer(self, layer: u8) -> [u8; 4] {
        match layer {
            0 => self.default_code,
            1 => self.default_fn_code,
            _ => [0, 0, 0, 0],
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct KeyAction {
    pub(crate) label: &'static str,
    pub(crate) code: [u8; 4],
}

pub(crate) const G75_PRO_KEYS: &[PhysicalKey] = &[
    // Row 0: Function row (15 keys)
    PhysicalKey {
        slot: 0,
        row: 0,
        label: "Esc",
        width: 42.,
        margin_left: 0.,
        is_modifier: true,
        default_code: [0, 0, 0, 41],
        default_fn_code: [7, 0, 0, 4],
    },
    PhysicalKey {
        slot: 6,
        row: 0,
        label: "F1",
        width: 42.,
        margin_left: 16.,
        is_modifier: false,
        default_code: [0, 0, 0, 58],
        default_fn_code: [2, 0, 0, 112],
    },
    PhysicalKey {
        slot: 12,
        row: 0,
        label: "F2",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 59],
        default_fn_code: [2, 0, 0, 111],
    },
    PhysicalKey {
        slot: 18,
        row: 0,
        label: "F3",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 60],
        default_fn_code: [0, 4, 0, 43],
    },
    PhysicalKey {
        slot: 24,
        row: 0,
        label: "F4",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 61],
        default_fn_code: [0, 8, 0, 8],
    },
    PhysicalKey {
        slot: 30,
        row: 0,
        label: "F5",
        width: 42.,
        margin_left: 12.,
        is_modifier: true,
        default_code: [0, 0, 0, 62],
        default_fn_code: [2, 0, 2, 35],
    },
    PhysicalKey {
        slot: 36,
        row: 0,
        label: "F6",
        width: 42.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 0, 0, 63],
        default_fn_code: [2, 0, 1, 138],
    },
    PhysicalKey {
        slot: 42,
        row: 0,
        label: "F7",
        width: 42.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 0, 0, 64],
        default_fn_code: [2, 0, 0, 182],
    },
    PhysicalKey {
        slot: 48,
        row: 0,
        label: "F8",
        width: 42.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 0, 0, 65],
        default_fn_code: [2, 0, 0, 205],
    },
    PhysicalKey {
        slot: 54,
        row: 0,
        label: "F9",
        width: 42.,
        margin_left: 12.,
        is_modifier: false,
        default_code: [0, 0, 0, 66],
        default_fn_code: [2, 0, 0, 181],
    },
    PhysicalKey {
        slot: 60,
        row: 0,
        label: "F10",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 67],
        default_fn_code: [2, 0, 0, 226],
    },
    PhysicalKey {
        slot: 66,
        row: 0,
        label: "F11",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 68],
        default_fn_code: [2, 0, 0, 234],
    },
    PhysicalKey {
        slot: 72,
        row: 0,
        label: "F12",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 69],
        default_fn_code: [2, 0, 0, 233],
    },
    PhysicalKey {
        slot: 78,
        row: 0,
        label: "Ins",
        width: 42.,
        margin_left: 16.,
        is_modifier: true,
        default_code: [0, 0, 0, 73],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 90,
        row: 0,
        label: "Del",
        width: 42.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 0, 0, 76],
        default_fn_code: [0, 0, 0, 0],
    },
    // Row 1: Number row (15 keys)
    PhysicalKey {
        slot: 1,
        row: 1,
        label: "` ~",
        width: 42.,
        margin_left: 0.,
        is_modifier: false,
        default_code: [0, 0, 0, 53],
        default_fn_code: [7, 0, 0, 8],
    },
    PhysicalKey {
        slot: 7,
        row: 1,
        label: "1",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 30],
        default_fn_code: [7, 0, 0, 5],
    },
    PhysicalKey {
        slot: 13,
        row: 1,
        label: "2",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 31],
        default_fn_code: [7, 0, 0, 6],
    },
    PhysicalKey {
        slot: 19,
        row: 1,
        label: "3",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 32],
        default_fn_code: [7, 0, 0, 7],
    },
    PhysicalKey {
        slot: 25,
        row: 1,
        label: "4",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 33],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 31,
        row: 1,
        label: "5",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 34],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 37,
        row: 1,
        label: "6",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 35],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 43,
        row: 1,
        label: "7",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 36],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 49,
        row: 1,
        label: "8",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 37],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 55,
        row: 1,
        label: "9",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 38],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 61,
        row: 1,
        label: "0",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 39],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 67,
        row: 1,
        label: "- _",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 45],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 73,
        row: 1,
        label: "= +",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 46],
        default_fn_code: [8, 2, 0, 0],
    },
    PhysicalKey {
        slot: 79,
        row: 1,
        label: "Bksp",
        width: 82.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 0, 0, 42],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 91,
        row: 1,
        label: "Home",
        width: 42.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 0, 0, 74],
        default_fn_code: [0, 0, 0, 0],
    },
    // Row 2: Top alpha row (15 keys)
    PhysicalKey {
        slot: 2,
        row: 2,
        label: "Tab",
        width: 60.,
        margin_left: 0.,
        is_modifier: true,
        default_code: [0, 0, 0, 43],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 8,
        row: 2,
        label: "Q",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 20],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 14,
        row: 2,
        label: "W",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 26],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 20,
        row: 2,
        label: "E",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 8],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 26,
        row: 2,
        label: "R",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 21],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 32,
        row: 2,
        label: "T",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 23],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 38,
        row: 2,
        label: "Y",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 28],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 44,
        row: 2,
        label: "U",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 24],
        default_fn_code: [0, 0, 0, 70],
    },
    PhysicalKey {
        slot: 50,
        row: 2,
        label: "I",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 12],
        default_fn_code: [0, 0, 0, 71],
    },
    PhysicalKey {
        slot: 56,
        row: 2,
        label: "O",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 18],
        default_fn_code: [0, 0, 0, 72],
    },
    PhysicalKey {
        slot: 62,
        row: 2,
        label: "P",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 19],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 68,
        row: 2,
        label: "[ {",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 47],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 74,
        row: 2,
        label: "] }",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 48],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 80,
        row: 2,
        label: "\\ |",
        width: 63.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 0, 0, 49],
        default_fn_code: [8, 0, 0, 0],
    },
    PhysicalKey {
        slot: 92,
        row: 2,
        label: "PgUp",
        width: 42.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 0, 0, 75],
        default_fn_code: [0, 0, 0, 0],
    },
    // Row 3: Home alpha row (14 keys)
    PhysicalKey {
        slot: 3,
        row: 3,
        label: "Caps",
        width: 72.,
        margin_left: 0.,
        is_modifier: true,
        default_code: [0, 0, 0, 57],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 9,
        row: 3,
        label: "A",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 4],
        default_fn_code: [7, 0, 0, 24],
    },
    PhysicalKey {
        slot: 15,
        row: 3,
        label: "S",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 22],
        default_fn_code: [7, 0, 0, 26],
    },
    PhysicalKey {
        slot: 21,
        row: 3,
        label: "D",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 7],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 27,
        row: 3,
        label: "F",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 9],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 33,
        row: 3,
        label: "G",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 10],
        default_fn_code: [7, 0, 0, 10],
    },
    PhysicalKey {
        slot: 39,
        row: 3,
        label: "H",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 11],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 45,
        row: 3,
        label: "J",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 13],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 51,
        row: 3,
        label: "K",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 14],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 57,
        row: 3,
        label: "L",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 15],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 63,
        row: 3,
        label: "; :",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 51],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 69,
        row: 3,
        label: "' \"",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 52],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 81,
        row: 3,
        label: "Enter",
        width: 98.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 0, 0, 40],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 93,
        row: 3,
        label: "PgDn",
        width: 42.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 0, 0, 78],
        default_fn_code: [0, 0, 0, 0],
    },
    // Row 4: Bottom alpha row (13 keys)
    PhysicalKey {
        slot: 4,
        row: 4,
        label: "Shift",
        width: 92.,
        margin_left: 0.,
        is_modifier: true,
        default_code: [0, 2, 0, 0],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 10,
        row: 4,
        label: "Z",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 29],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 16,
        row: 4,
        label: "X",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 27],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 22,
        row: 4,
        label: "C",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 6],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 28,
        row: 4,
        label: "V",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 25],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 34,
        row: 4,
        label: "B",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 5],
        default_fn_code: [7, 0, 0, 17],
    },
    PhysicalKey {
        slot: 40,
        row: 4,
        label: "N",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 17],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 46,
        row: 4,
        label: "M",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 16],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 52,
        row: 4,
        label: ", <",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 54],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 58,
        row: 4,
        label: ". >",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 55],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 64,
        row: 4,
        label: "/ ?",
        width: 42.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 56],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 82,
        row: 4,
        label: "Shift",
        width: 78.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 32, 0, 0],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 88,
        row: 4,
        label: "↑",
        width: 42.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 0, 0, 82],
        default_fn_code: [8, 3, 1, 0],
    },
    PhysicalKey {
        slot: 94,
        row: 4,
        label: "End",
        width: 42.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 0, 0, 77],
        default_fn_code: [0, 0, 0, 0],
    },
    // Row 5: Bottom modifier + arrow row (10 keys)
    PhysicalKey {
        slot: 5,
        row: 5,
        label: "Ctrl",
        width: 50.,
        margin_left: 0.,
        is_modifier: true,
        default_code: [0, 1, 0, 0],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 11,
        row: 5,
        label: "Win/Opt",
        width: 50.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 8, 0, 0],
        default_fn_code: [7, 0, 0, 1],
    },
    PhysicalKey {
        slot: 17,
        row: 5,
        label: "Alt/Cmd",
        width: 50.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 4, 0, 0],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 35,
        row: 5,
        label: "Space",
        width: 286.,
        margin_left: 4.,
        is_modifier: false,
        default_code: [0, 0, 0, 44],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 53,
        row: 5,
        label: "Fn",
        width: 54.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [13, 0, 0, 0],
        default_fn_code: [13, 0, 0, 0],
    },
    PhysicalKey {
        slot: 59,
        row: 5,
        label: "Ctrl",
        width: 54.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 16, 0, 0],
        default_fn_code: [0, 0, 0, 0],
    },
    PhysicalKey {
        slot: 83,
        row: 5,
        label: "←",
        width: 42.,
        margin_left: 28.,
        is_modifier: true,
        default_code: [0, 0, 0, 80],
        default_fn_code: [8, 4, 2, 0],
    },
    PhysicalKey {
        slot: 89,
        row: 5,
        label: "↓",
        width: 42.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 0, 0, 81],
        default_fn_code: [8, 3, 2, 0],
    },
    PhysicalKey {
        slot: 95,
        row: 5,
        label: "→",
        width: 42.,
        margin_left: 4.,
        is_modifier: true,
        default_code: [0, 0, 0, 79],
        default_fn_code: [8, 4, 1, 0],
    },
];

pub(crate) fn physical_key(slot: usize) -> Option<&'static PhysicalKey> {
    G75_PRO_KEYS.iter().find(|key| key.slot == slot)
}

pub(crate) const BASIC_KEY_CHOICES: &[KeyAction] = &[
    KeyAction {
        label: "Esc",
        code: [0, 0, 0, 41],
    },
    KeyAction {
        label: "Tab",
        code: [0, 0, 0, 43],
    },
    KeyAction {
        label: "Caps Lock",
        code: [0, 0, 0, 57],
    },
    KeyAction {
        label: "Enter",
        code: [0, 0, 0, 40],
    },
    KeyAction {
        label: "Backspace",
        code: [0, 0, 0, 42],
    },
    KeyAction {
        label: "Space",
        code: [0, 0, 0, 44],
    },
    KeyAction {
        label: "Delete",
        code: [0, 0, 0, 76],
    },
    KeyAction {
        label: "Insert",
        code: [0, 0, 0, 73],
    },
    KeyAction {
        label: "Home",
        code: [0, 0, 0, 74],
    },
    KeyAction {
        label: "End",
        code: [0, 0, 0, 77],
    },
    KeyAction {
        label: "Page Up",
        code: [0, 0, 0, 75],
    },
    KeyAction {
        label: "Page Down",
        code: [0, 0, 0, 78],
    },
    KeyAction {
        label: "Left Ctrl",
        code: [0, 1, 0, 0],
    },
    KeyAction {
        label: "Left Shift",
        code: [0, 2, 0, 0],
    },
    KeyAction {
        label: "Left Option / Alt",
        code: [0, 4, 0, 0],
    },
    KeyAction {
        label: "Left Command / Win",
        code: [0, 8, 0, 0],
    },
    KeyAction {
        label: "Right Ctrl",
        code: [0, 16, 0, 0],
    },
    KeyAction {
        label: "Right Shift",
        code: [0, 32, 0, 0],
    },
    KeyAction {
        label: "Right Option",
        code: [0, 64, 0, 0],
    },
    KeyAction {
        label: "Right Command",
        code: [0, 128, 0, 0],
    },
    KeyAction {
        label: "A",
        code: [0, 0, 0, 4],
    },
    KeyAction {
        label: "B",
        code: [0, 0, 0, 5],
    },
    KeyAction {
        label: "C",
        code: [0, 0, 0, 6],
    },
    KeyAction {
        label: "D",
        code: [0, 0, 0, 7],
    },
    KeyAction {
        label: "E",
        code: [0, 0, 0, 8],
    },
    KeyAction {
        label: "F",
        code: [0, 0, 0, 9],
    },
    KeyAction {
        label: "G",
        code: [0, 0, 0, 10],
    },
    KeyAction {
        label: "H",
        code: [0, 0, 0, 11],
    },
    KeyAction {
        label: "I",
        code: [0, 0, 0, 12],
    },
    KeyAction {
        label: "J",
        code: [0, 0, 0, 13],
    },
    KeyAction {
        label: "K",
        code: [0, 0, 0, 14],
    },
    KeyAction {
        label: "L",
        code: [0, 0, 0, 15],
    },
    KeyAction {
        label: "M",
        code: [0, 0, 0, 16],
    },
    KeyAction {
        label: "N",
        code: [0, 0, 0, 17],
    },
    KeyAction {
        label: "O",
        code: [0, 0, 0, 18],
    },
    KeyAction {
        label: "P",
        code: [0, 0, 0, 19],
    },
    KeyAction {
        label: "Q",
        code: [0, 0, 0, 20],
    },
    KeyAction {
        label: "R",
        code: [0, 0, 0, 21],
    },
    KeyAction {
        label: "S",
        code: [0, 0, 0, 22],
    },
    KeyAction {
        label: "T",
        code: [0, 0, 0, 23],
    },
    KeyAction {
        label: "U",
        code: [0, 0, 0, 24],
    },
    KeyAction {
        label: "V",
        code: [0, 0, 0, 25],
    },
    KeyAction {
        label: "W",
        code: [0, 0, 0, 26],
    },
    KeyAction {
        label: "X",
        code: [0, 0, 0, 27],
    },
    KeyAction {
        label: "Y",
        code: [0, 0, 0, 28],
    },
    KeyAction {
        label: "Z",
        code: [0, 0, 0, 29],
    },
    KeyAction {
        label: "1",
        code: [0, 0, 0, 30],
    },
    KeyAction {
        label: "2",
        code: [0, 0, 0, 31],
    },
    KeyAction {
        label: "3",
        code: [0, 0, 0, 32],
    },
    KeyAction {
        label: "4",
        code: [0, 0, 0, 33],
    },
    KeyAction {
        label: "5",
        code: [0, 0, 0, 34],
    },
    KeyAction {
        label: "6",
        code: [0, 0, 0, 35],
    },
    KeyAction {
        label: "7",
        code: [0, 0, 0, 36],
    },
    KeyAction {
        label: "8",
        code: [0, 0, 0, 37],
    },
    KeyAction {
        label: "9",
        code: [0, 0, 0, 38],
    },
    KeyAction {
        label: "0",
        code: [0, 0, 0, 39],
    },
    KeyAction {
        label: "F1",
        code: [0, 0, 0, 58],
    },
    KeyAction {
        label: "F2",
        code: [0, 0, 0, 59],
    },
    KeyAction {
        label: "F3",
        code: [0, 0, 0, 60],
    },
    KeyAction {
        label: "F4",
        code: [0, 0, 0, 61],
    },
    KeyAction {
        label: "F5",
        code: [0, 0, 0, 62],
    },
    KeyAction {
        label: "F6",
        code: [0, 0, 0, 63],
    },
    KeyAction {
        label: "F7",
        code: [0, 0, 0, 64],
    },
    KeyAction {
        label: "F8",
        code: [0, 0, 0, 65],
    },
    KeyAction {
        label: "F9",
        code: [0, 0, 0, 66],
    },
    KeyAction {
        label: "F10",
        code: [0, 0, 0, 67],
    },
    KeyAction {
        label: "F11",
        code: [0, 0, 0, 68],
    },
    KeyAction {
        label: "F12",
        code: [0, 0, 0, 69],
    },
    KeyAction {
        label: "Arrow ↑",
        code: [0, 0, 0, 82],
    },
    KeyAction {
        label: "Arrow ↓",
        code: [0, 0, 0, 81],
    },
    KeyAction {
        label: "Arrow ←",
        code: [0, 0, 0, 80],
    },
    KeyAction {
        label: "Arrow →",
        code: [0, 0, 0, 79],
    },
];

pub(crate) const SHORTCUT_CHOICES: &[KeyAction] = &[
    KeyAction {
        label: "Cmd + C (Copy)",
        code: [0, 8, 0, 6],
    },
    KeyAction {
        label: "Cmd + V (Paste)",
        code: [0, 8, 0, 25],
    },
    KeyAction {
        label: "Cmd + X (Cut)",
        code: [0, 8, 0, 27],
    },
    KeyAction {
        label: "Cmd + Z (Undo)",
        code: [0, 8, 0, 29],
    },
    KeyAction {
        label: "Cmd + A (All)",
        code: [0, 8, 0, 4],
    },
    KeyAction {
        label: "Cmd + Space (Spotlight)",
        code: [0, 8, 0, 44],
    },
    KeyAction {
        label: "Cmd + Tab (Switch App)",
        code: [0, 8, 0, 43],
    },
    KeyAction {
        label: "Cmd + W (Close Tab)",
        code: [0, 8, 0, 26],
    },
    KeyAction {
        label: "Cmd + Shift + 4 (Capture)",
        code: [0, 10, 0, 33],
    },
    KeyAction {
        label: "Ctrl + C",
        code: [0, 1, 0, 6],
    },
    KeyAction {
        label: "Ctrl + V",
        code: [0, 1, 0, 25],
    },
    KeyAction {
        label: "Alt + Tab",
        code: [0, 4, 0, 43],
    },
];

pub(crate) const MEDIA_CHOICES: &[KeyAction] = &[
    KeyAction {
        label: "Play / Pause",
        code: [2, 0, 0, 205],
    },
    KeyAction {
        label: "Next Track",
        code: [2, 0, 0, 181],
    },
    KeyAction {
        label: "Prev Track",
        code: [2, 0, 0, 182],
    },
    KeyAction {
        label: "Stop",
        code: [2, 0, 0, 183],
    },
    KeyAction {
        label: "Mute",
        code: [2, 0, 0, 226],
    },
    KeyAction {
        label: "Volume +",
        code: [2, 0, 0, 233],
    },
    KeyAction {
        label: "Volume −",
        code: [2, 0, 0, 234],
    },
    KeyAction {
        label: "Brightness −",
        code: [2, 0, 0, 112],
    },
    KeyAction {
        label: "Brightness +",
        code: [2, 0, 0, 111],
    },
    KeyAction {
        label: "Calculator",
        code: [2, 0, 1, 146],
    },
];

pub(crate) const MOUSE_CHOICES: &[KeyAction] = &[
    KeyAction {
        label: "Left Click",
        code: [1, 0, 1, 1],
    },
    KeyAction {
        label: "Right Click",
        code: [1, 0, 1, 2],
    },
    KeyAction {
        label: "Middle Click",
        code: [1, 0, 1, 4],
    },
    KeyAction {
        label: "Mouse Back",
        code: [1, 0, 1, 8],
    },
    KeyAction {
        label: "Mouse Forward",
        code: [1, 0, 1, 16],
    },
];

pub(crate) const SPECIAL_CHOICES: &[KeyAction] = &[
    KeyAction {
        label: "Fn Layer",
        code: [13, 0, 0, 0],
    },
    KeyAction {
        label: "Disable Key",
        code: [0, 0, 0, 0],
    },
];

pub(crate) fn decode_key_code(code: [u8; 4]) -> String {
    match code {
        [0, 0, 0, 0] => return "—".into(),
        [3, mode, 1, idx] => {
            return format!(
                "M{idx}·{}",
                match mode {
                    2 => "∞",
                    4 => "H",
                    _ => "1x",
                }
            );
        }
        [13, 0, 0, 0] => return "Fn".into(),
        [1, 0, 1, 1] => return "L-Clk".into(),
        [1, 0, 1, 2] => return "R-Clk".into(),
        [1, 0, 1, 4] => return "M-Clk".into(),
        [1, 0, 1, 8] => return "M-Back".into(),
        [1, 0, 1, 16] => return "M-Fwd".into(),
        [2, 0, 0, 205] => return "Play".into(),
        [2, 0, 0, 181] => return "Next".into(),
        [2, 0, 0, 182] => return "Prev".into(),
        [2, 0, 0, 226] => return "Mute".into(),
        [2, 0, 0, 233] => return "Vol+".into(),
        [2, 0, 0, 234] => return "Vol−".into(),
        [2, 0, 0, 111] => return "Bri+".into(),
        [2, 0, 0, 112] => return "Bri−".into(),
        [2, 0, 1, 146] => return "Calc".into(),
        [7, 0, 0, n] => return format!("Bt{n}"),
        [8, a, b, c] => return format!("L{a}.{b}.{c}"),
        _ => {}
    }

    if code[0] == 0 {
        let mods = code[1];
        let key = code[3];
        if mods != 0 && key == 0 {
            return match mods {
                1 => "LCtrl",
                2 => "LShft",
                4 => "LOpt",
                8 => "LCmd",
                16 => "RCtrl",
                32 => "RShft",
                64 => "ROpt",
                128 => "RCmd",
                _ => "Mod",
            }
            .into();
        }
        let key_name = match key {
            4..=29 => {
                let ch = (b'A' + (key - 4)) as char;
                ch.to_string()
            }
            30..=38 => {
                let ch = (b'1' + (key - 30)) as char;
                ch.to_string()
            }
            39 => "0".into(),
            40 => "Enter".into(),
            41 => "Esc".into(),
            42 => "Bksp".into(),
            43 => "Tab".into(),
            44 => "Space".into(),
            45 => "-".into(),
            46 => "=".into(),
            47 => "[".into(),
            48 => "]".into(),
            49 => "\\".into(),
            51 => ";".into(),
            52 => "'".into(),
            53 => "`".into(),
            54 => ",".into(),
            55 => ".".into(),
            56 => "/".into(),
            57 => "Caps".into(),
            58..=69 => format!("F{}", key - 57),
            73 => "Ins".into(),
            74 => "Home".into(),
            75 => "PgUp".into(),
            76 => "Del".into(),
            77 => "End".into(),
            78 => "PgDn".into(),
            79 => "→".into(),
            80 => "←".into(),
            81 => "↓".into(),
            82 => "↑".into(),
            _ => format!("{key:02X}"),
        };
        if mods == 0 {
            return key_name;
        }
        let mut prefix = String::new();
        if mods & 1 != 0 || mods & 16 != 0 {
            prefix.push_str("C+");
        }
        if mods & 2 != 0 || mods & 32 != 0 {
            prefix.push_str("S+");
        }
        if mods & 4 != 0 || mods & 64 != 0 {
            prefix.push_str("O+");
        }
        if mods & 8 != 0 || mods & 128 != 0 {
            prefix.push_str("⌘+");
        }
        return format!("{prefix}{key_name}");
    }

    format!("{:02X}:{:02X}", code[0], code[3])
}
