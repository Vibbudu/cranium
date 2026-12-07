#[derive(Debug, Clone)]
pub struct SpaceTheme {
    pub id: &'static str,
    pub name: &'static str,
    pub gradient_start: [u8; 3],
    pub gradient_mid: [u8; 3],
    pub gradient_end: [u8; 3],
    pub accent: [u8; 3],
    pub dark_tint: [u8; 4],
    pub light_tint: [u8; 4],
    pub prefers_dark: bool,
}

/// Curated Cranium Context & Space palettes (`ctx-orange`, `ctx-pink`, `ctx-yellow`, `ctx-green`, `tertiary`).
pub const SPACE_THEMES: &[SpaceTheme] = &[
    SpaceTheme {
        id: "cobalt",
        name: "Cranium Slate",
        gradient_start: [31, 31, 31],
        gradient_mid: [31, 31, 31],
        gradient_end: [31, 31, 31],
        accent: [53, 81, 210], // #3551D2 Cranium Primary40 (resolves to #90B1FF in dark mode)
        dark_tint: [31, 31, 31, 250],
        light_tint: [241, 243, 244, 250],
        prefers_dark: true,
    },
    SpaceTheme {
        id: "ocean",
        name: "Ocean Blue",
        gradient_start: [14, 18, 26],
        gradient_mid: [24, 30, 42],
        gradient_end: [14, 14, 17],
        accent: [142, 205, 255], // #8ECDFF Ocean Sky Tertiary
        dark_tint: [24, 28, 36, 250],
        light_tint: [240, 244, 250, 250],
        prefers_dark: true,
    },
    SpaceTheme {
        id: "dusk",
        name: "Orchid Studio",
        gradient_start: [26, 20, 30],
        gradient_mid: [36, 28, 42],
        gradient_end: [14, 14, 17],
        accent: [240, 171, 252], // #F0ABFC ctx-pink
        dark_tint: [30, 25, 34, 250],
        light_tint: [248, 242, 250, 250],
        prefers_dark: true,
    },
    SpaceTheme {
        id: "sage",
        name: "Lime Focus",
        gradient_start: [18, 22, 17],
        gradient_mid: [26, 32, 24],
        gradient_end: [14, 14, 17],
        accent: [101, 163, 13], // #65A30D ctx-green
        dark_tint: [24, 28, 24, 250],
        light_tint: [243, 247, 240, 250],
        prefers_dark: true,
    },
    SpaceTheme {
        id: "sand",
        name: "Alabaster Light",
        gradient_start: [251, 248, 252],
        gradient_mid: [246, 242, 247],
        gradient_end: [240, 237, 241],
        accent: [174, 50, 0], // #AE3200 light primary
        dark_tint: [36, 32, 34, 250],
        light_tint: [246, 242, 247, 252],
        prefers_dark: false,
    },
    SpaceTheme {
        id: "amber",
        name: "Saffron Gold",
        gradient_start: [28, 24, 16],
        gradient_mid: [38, 33, 22],
        gradient_end: [14, 14, 17],
        accent: [234, 179, 8], // #EAB308 ctx-yellow
        dark_tint: [30, 28, 22, 250],
        light_tint: [250, 246, 236, 250],
        prefers_dark: true,
    },
    SpaceTheme {
        id: "rose",
        name: "Crimson Tile",
        gradient_start: [28, 16, 20],
        gradient_mid: [40, 22, 26],
        gradient_end: [14, 14, 17],
        accent: [200, 30, 43], // #C81E2B tile-crimson
        dark_tint: [32, 24, 26, 250],
        light_tint: [252, 240, 242, 250],
        prefers_dark: true,
    },
    SpaceTheme {
        id: "pastel",
        name: "Ice Studio",
        gradient_start: [246, 242, 247],
        gradient_mid: [234, 231, 235],
        gradient_end: [240, 237, 241],
        accent: [0, 100, 148], // #006494 light tertiary
        dark_tint: [28, 30, 38, 250],
        light_tint: [246, 242, 247, 252],
        prefers_dark: false,
    },
    SpaceTheme {
        id: "graphite",
        name: "Carbon Mono",
        gradient_start: [14, 14, 17],
        gradient_mid: [31, 31, 34],
        gradient_end: [19, 19, 22],
        accent: [228, 225, 229], // #E4E1E5 monochrome highlight
        dark_tint: [27, 27, 30, 250],
        light_tint: [240, 237, 241, 250],
        prefers_dark: true,
    },
];

/// Cranium preset folder swatch colors
pub const FOLDER_GROUP_COLORS: &[[u8; 3]] = &[
    [108, 186, 217], // Teal / Cyan
    [102, 103, 137], // Slate Indigo
    [242, 155, 187], // Pink
    [242, 94, 107],  // Coral Red
    [255, 133, 88],  // Orange
    [248, 213, 88],  // Yellow
    [52, 232, 149],  // Mint
    [166, 114, 157], // Plum
];

pub fn get_space_theme(id: &str) -> &'static SpaceTheme {
    SPACE_THEMES
        .iter()
        .find(|t| t.id == id)
        .unwrap_or(&SPACE_THEMES[0])
}
