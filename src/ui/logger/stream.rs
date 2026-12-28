use super::{LogLayout, MUTED, PanelStyle, Surface};
use crate::ui::clean;
use regex::Regex;
use std::{collections::HashMap, sync::LazyLock};

#[derive(Default)]
pub struct StreamView {
    pub title: String,
    pub tags: Vec<String>,
    pub inside: Vec<String>,
    pub gray: String,
    pub styles: HashMap<String, String>,
}
impl StreamView {
    pub fn render(&self, s: Surface, text: &str, elapsed: f64) -> String {
        let layout = LogLayout::new(s);
        let s = layout.inner;
        let paint = |text: &str, key: &str, style: &str| {
            s.paint(text, self.styles.get(key).map_or(style, String::as_str))
        };
        static TAG: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"<(/?)([\w:.-]+)(?:[^"'<>]|"[^"]*"|'[^']*')*>"#).unwrap()
        });
        static TOKEN: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#""[^"]*"|'[^']*'|[\w:.-]+|[^\s]"#).unwrap());
        let text = clean(text);
        let mut stack: Vec<&str> = vec![];
        let mut body = String::new();
        let mut prev = 0;
        let inside = |v: &str, nested: bool| {
            if nested {
                paint(v, "inside", "cyan")
            } else {
                paint(v, "text", "")
            }
        };
        for cap in TAG.captures_iter(&text) {
            let m = cap.get(0).unwrap();
            let name = cap.get(2).unwrap();
            body += &inside(&text[prev..m.start()], !stack.is_empty());
            if self.tags.iter().any(|t| t == name.as_str()) {
                let mut pos = 0;
                for token in TOKEN.find_iter(m.as_str()) {
                    body += &m.as_str()[pos..token.start()];
                    let v = token.as_str();
                    let (key, style) = match v {
                        "<" | ">" => ("bracket", "yellow"),
                        "/" | "=" => ("punct", "yellow"),
                        _ if v.starts_with(['\'', '"']) => ("value", "green"),
                        _ if m.start() + token.start() == name.start() => ("tag", "vue_primary"),
                        _ => ("attr", "blue"),
                    };
                    body += &paint(v, key, style);
                    pos = token.end();
                }
            } else {
                body += &s.paint(m.as_str(), &self.gray)
            }
            if &cap[1] == "/" {
                if let Some(i) = stack.iter().rposition(|n| *n == name.as_str()) {
                    stack.truncate(i)
                }
            } else if !m.as_str().ends_with("/>") && self.inside.iter().any(|t| t == name.as_str())
            {
                stack.push(name.as_str())
            }
            prev = m.end();
        }
        body += &inside(&text[prev..], !stack.is_empty());
        layout.block(&s.panel(
            &body,
            PanelStyle {
                title: &s.shade(&self.title),
                subtitle: &paint(&format!("Elapsed: {elapsed:.2}s"), "timer", MUTED),
                ..PanelStyle::default()
            },
        ))
    }
}
