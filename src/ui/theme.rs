use Color::Rgb;
use ratatui::style::Color;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Theme {
    #[default]
    Aurora,
    Ember,
    Paper,
}
#[derive(Clone, Copy, Debug)]
pub struct UITheme {
    pub background: Color,
    pub surface: Color,
    pub line: Color,
    pub text: Color,
    pub muted: Color,
    pub primary: Color,
    pub secondary: Color,
    pub success: Color,
    pub warning: Color,
    pub error: Color,
}
impl Default for UITheme {
    fn default() -> Self {
        Theme::Aurora.palette()
    }
}
impl Theme {
    pub fn palette(self) -> UITheme {
        let base = UITheme {
            background: Rgb(14, 19, 26),
            surface: Rgb(26, 35, 46),
            line: Rgb(53, 66, 81),
            text: Rgb(231, 237, 252),
            muted: Rgb(149, 164, 184),
            primary: Rgb(117, 210, 182),
            secondary: Rgb(134, 163, 218),
            success: Rgb(118, 231, 169),
            warning: Rgb(255, 202, 128),
            error: Rgb(255, 128, 149),
        };
        match self {
            Self::Aurora => base,
            Self::Ember => UITheme {
                background: Rgb(26, 16, 26),
                surface: Rgb(47, 29, 42),
                line: Rgb(88, 57, 72),
                primary: Rgb(255, 193, 110),
                secondary: Rgb(255, 118, 171),
                muted: Rgb(193, 159, 177),
                ..base
            },
            Self::Paper => UITheme {
                background: Rgb(245, 246, 250),
                surface: Rgb(229, 233, 244),
                line: Rgb(178, 189, 210),
                primary: Rgb(0, 105, 97),
                secondary: Rgb(103, 64, 191),
                text: Rgb(26, 35, 57),
                muted: Rgb(83, 99, 129),
                success: Rgb(21, 119, 75),
                warning: Rgb(156, 82, 4),
                error: Rgb(186, 29, 66),
            },
        }
    }
}
pub(crate) fn mix(a: Color, b: Color, f: f64) -> Color {
    let (Rgb(r, g, b), Rgb(x, y, z)) = (a, b) else {
        return a;
    };
    let lerp = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * f.clamp(0., 1.)) as u8;
    Rgb(lerp(r, x), lerp(g, y), lerp(b, z))
}
