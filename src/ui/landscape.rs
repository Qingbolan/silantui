use super::{UITheme, mix};
use ratatui::prelude::*;

/// A small topographic vignette. Each braille cell samples two columns by four rows.
/// Nearer slopes mask the contours behind them, including the lower part of the sun.
fn ridge(frame: &mut Frame, area: Rect, t: UITheme) {
    let w = area.width as usize;
    let h = area.height as usize;
    let mut dots = vec![0u8; w * h];
    let mut ink = vec![t.background; w * h];
    for x in 0..w * 2 {
        let u = x as f64 / (2 * w) as f64;
        let mut horizon = h * 4;
        let mut dot = |y: usize, tint: Color| {
            let i = (y / 4) * w + x / 2;
            dots[i] |= [[1, 2, 4, 64], [8, 16, 32, 128]][x % 2][y % 4];
            ink[i] = tint;
        };
        for line in 0..24 {
            let z = line as f64 / 23.;
            let peak = |pos: f64, spread: f64| (-((u - pos) / spread).abs().powf(1.55)).exp();
            let elevation = 0.32 * peak(0.16 + 0.33 * z, 0.143)
                + 0.43 * peak(0.79 - 0.1 * z, 0.155)
                + 0.033 * (20. * u + 6. * z).sin()
                + 0.013 * (52. * u + 9. * z).cos();
            let y = (0.96 - 0.23 * z - elevation * (0.22 + 0.78 * z)) * h as f64 * 4.;
            let y = y.max(0.) as usize;
            if y < horizon {
                let tint = mix(t.secondary, t.primary, z);
                let fade = (u * (1. - u) * 5.).min(1.) * (0.22 + z * 0.7);
                dot(y, mix(t.background, tint, fade));
                horizon = y;
            }
        }
        let radius = h as f64 * 0.77;
        let dx = x as f64 - 0.84 * w as f64;
        for y in 0..horizon.saturating_sub(1) {
            let dy = y as f64 - 1.38 * h as f64;
            if dx * dx + dy * dy < radius * radius && (dy < 0. || y % 3 != 0) {
                dot(y, mix(t.background, t.primary, 0.88 - 0.36 * dy / radius))
            }
        }
    }
    for (i, bits) in dots.into_iter().enumerate() {
        if bits != 0 {
            frame.buffer_mut()[(area.x + (i % w) as u16, area.y + (i / w) as u16)]
                .set_char(char::from_u32(0x2800 + bits as u32).unwrap())
                .set_fg(ink[i]);
        }
    }
}

pub(super) fn welcome(
    frame: &mut Frame,
    area: Rect,
    t: UITheme,
    title: &str,
    shortcuts: [(&str, &str); 3],
) {
    if area.is_empty() {
        return;
    }
    let wide = area.width >= 66 && area.height >= 9;
    let w = area.width.min(84);
    let x = area.x + (area.width - w) / 2;
    if wide {
        let h = area.height.min(11);
        ridge(
            frame,
            Rect::new(x + 30, area.y + (area.height - h) / 2, w - 30, h),
            t,
        );
    }
    let rows = if area.height >= 5 { 5 } else { 1 };
    let top = area.y + (area.height - rows) / 2;
    let label_width = if wide { 30 } else { w };
    let draw = |frame: &mut Frame, line: Line, y| {
        frame.render_widget(
            if wide { line } else { line.centered() },
            Rect::new(x, y, label_width, 1),
        )
    };
    draw(frame, Line::from(title.fg(t.text).bold()), top);
    if rows == 5 {
        for (i, (command, label)) in shortcuts.into_iter().enumerate() {
            draw(
                frame,
                Line::from(vec![
                    format!("{command:<9}").fg(t.primary),
                    label.fg(t.muted),
                ]),
                top + 2 + i as u16,
            );
        }
    }
}
