//! 原创线性图标，坐标基于 24 × 24 网格。

use eframe::egui::epaint::EllipseShape;
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, vec2};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Open,
    Prev,
    Next,
    Minus,
    Plus,
    Fit,
    Left,
    Right,
    Trash,
    Print,
    Share,
    Info,
    Moon,
    Sun,
    Pin,
    Full,
    Strip,
    About,
    Options,
    Close,
    Copy,
    Formats,
    Look,
}

/// 分享面板里的去处，自己画的简化图形，用各自的代表颜色便于辨认。
#[derive(Clone, Copy, PartialEq)]
pub enum Brand {
    WeChat,
    Qq,
    Facebook,
    X,
}

pub fn draw_brand(p: &Painter, rect: Rect, brand: Brand, ink: Color32) {
    let k = rect.width() / 24.0;
    let at = |x: f32, y: f32| -> Pos2 { rect.min + vec2(x, y) * k };
    let oval = |x, y, rx, ry, color| {
        p.add(EllipseShape::filled(at(x, y), vec2(rx, ry) * k, color));
    };
    let shape = |pts: &[(f32, f32)], color| {
        p.add(Shape::convex_polygon(
            pts.iter().map(|&(x, y)| at(x, y)).collect(),
            color,
            Stroke::NONE,
        ));
    };
    let line = |pts: &[(f32, f32)], width: f32, color| {
        p.add(Shape::line(
            pts.iter().map(|&(x, y)| at(x, y)).collect(),
            Stroke::new(width * k, color),
        ));
    };
    match brand {
        Brand::WeChat => {
            let green = Color32::from_rgb(0x12, 0xb8, 0x5a);
            let light = Color32::from_rgb(0x7f, 0xdc, 0x9f);
            oval(9.5, 9.5, 8.0, 6.6, green);
            shape(&[(4.5, 13.0), (9.0, 15.5), (4.2, 18.0)], green);
            oval(16.0, 15.5, 6.5, 5.3, light);
            shape(&[(20.5, 18.0), (16.5, 20.0), (21.0, 22.0)], light);
            for (x, y, color) in [
                (6.8, 8.2, Color32::WHITE),
                (12.2, 8.2, Color32::WHITE),
                (13.9, 14.6, Color32::from_rgb(0x0b, 0x5c, 0x30)),
                (18.1, 14.6, Color32::from_rgb(0x0b, 0x5c, 0x30)),
            ] {
                oval(x, y, 1.1, 1.1, color);
            }
        }
        Brand::Qq => {
            let body = Color32::from_rgb(0x25, 0x29, 0x31);
            let yellow = Color32::from_rgb(0xff, 0xb4, 0x1f);
            let red = Color32::from_rgb(0xe8, 0x3b, 0x3b);
            oval(8.0, 21.0, 3.8, 1.8, yellow);
            oval(16.0, 21.0, 3.8, 1.8, yellow);
            oval(4.8, 14.5, 1.8, 3.8, body);
            oval(19.2, 14.5, 1.8, 3.8, body);
            oval(12.0, 14.3, 7.2, 7.0, body);
            oval(12.0, 8.2, 6.0, 6.8, body);
            oval(12.0, 16.3, 5.0, 4.8, Color32::WHITE);
            line(&[(6.2, 12.0), (12.0, 13.4), (17.8, 12.0)], 2.2, red);
            oval(9.9, 6.6, 1.5, 2.1, Color32::WHITE);
            oval(14.1, 6.6, 1.5, 2.1, Color32::WHITE);
            oval(10.3, 6.9, 0.7, 1.0, body);
            oval(13.7, 6.9, 0.7, 1.0, body);
            oval(12.0, 10.0, 3.2, 1.1, yellow);
        }
        Brand::Facebook => {
            oval(12.0, 12.0, 10.0, 10.0, Color32::from_rgb(0x18, 0x6f, 0xe8));
            let white = Color32::WHITE;
            line(
                &[(16.0, 6.6), (14.2, 6.6), (12.9, 7.9), (12.9, 21.0)],
                2.6,
                white,
            );
            line(&[(9.2, 12.4), (15.8, 12.4)], 2.4, white);
        }
        Brand::X => {
            line(&[(5.0, 4.0), (19.0, 20.0)], 3.6, ink);
            line(&[(19.0, 4.0), (5.0, 20.0)], 1.7, ink);
        }
    }
}

pub fn draw(p: &Painter, rect: Rect, icon: Icon, stroke: Stroke) {
    let k = rect.width() / 24.0;
    let at = |x: f32, y: f32| -> Pos2 { rect.min + vec2(x, y) * k };
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(
            pts.iter().map(|&(x, y)| at(x, y)).collect(),
            stroke,
        ));
    };
    let frame = |x0, y0, x1, y1| {
        p.rect_stroke(
            Rect::from_min_max(at(x0, y0), at(x1, y1)),
            2.0 * k,
            stroke,
            eframe::egui::StrokeKind::Middle,
        );
    };
    let arc = |cx: f32, cy: f32, r: f32, a: f32, b: f32| {
        let pts = (0..=28).map(|i| {
            let t = a + (b - a) * i as f32 / 28.0;
            at(cx + r * t.cos(), cy + r * t.sin())
        });
        p.add(Shape::line(pts.collect(), stroke));
    };
    let dot = |x, y| {
        p.circle_filled(at(x, y), stroke.width * 0.75, stroke.color);
    };
    match icon {
        Icon::Open => line(&[
            (3.5, 18.5),
            (3.5, 5.5),
            (9.0, 5.5),
            (11.0, 8.0),
            (20.5, 8.0),
            (20.5, 18.5),
            (3.5, 18.5),
        ]),
        Icon::Prev => line(&[(14.5, 5.5), (8.0, 12.0), (14.5, 18.5)]),
        Icon::Next => line(&[(9.5, 5.5), (16.0, 12.0), (9.5, 18.5)]),
        Icon::Minus => line(&[(5.5, 12.0), (18.5, 12.0)]),
        Icon::Plus => {
            line(&[(5.5, 12.0), (18.5, 12.0)]);
            line(&[(12.0, 5.5), (12.0, 18.5)]);
        }
        Icon::Fit => {
            frame(3.0, 5.0, 21.0, 19.0);
            line(&[(7.0, 12.0), (17.0, 12.0)]);
            line(&[(9.5, 9.5), (7.0, 12.0), (9.5, 14.5)]);
            line(&[(14.5, 9.5), (17.0, 12.0), (14.5, 14.5)]);
        }
        Icon::Left => {
            arc(12.0, 12.5, 7.5, -PI * 0.86, PI * 0.86);
            line(&[(4.6, 4.2), (4.9, 9.3), (10.0, 9.0)]);
        }
        Icon::Right => {
            arc(12.0, 12.5, 7.5, -PI * 0.14, -PI * 1.86);
            line(&[(19.4, 4.2), (19.1, 9.3), (14.0, 9.0)]);
        }
        Icon::Trash => {
            line(&[(4.5, 7.0), (19.5, 7.0)]);
            line(&[(9.0, 7.0), (9.0, 4.0), (15.0, 4.0), (15.0, 7.0)]);
            line(&[(6.5, 7.0), (7.5, 20.0), (16.5, 20.0), (17.5, 7.0)]);
            line(&[(10.3, 11.0), (10.3, 16.0)]);
            line(&[(13.7, 11.0), (13.7, 16.0)]);
        }
        Icon::Print => {
            line(&[(7.0, 9.0), (7.0, 4.0), (17.0, 4.0), (17.0, 9.0)]);
            line(&[
                (7.0, 17.0),
                (3.5, 17.0),
                (3.5, 9.0),
                (20.5, 9.0),
                (20.5, 17.0),
                (17.0, 17.0),
            ]);
            frame(7.0, 14.0, 17.0, 20.5);
        }
        Icon::Share => {
            line(&[(12.0, 15.0), (12.0, 4.0)]);
            line(&[(8.0, 8.0), (12.0, 4.0), (16.0, 8.0)]);
            line(&[(5.0, 13.0), (5.0, 19.5), (19.0, 19.5), (19.0, 13.0)]);
        }
        Icon::Info => {
            arc(12.0, 12.0, 8.5, 0.0, TAU);
            line(&[(12.0, 11.0), (12.0, 16.2)]);
            dot(12.0, 7.9);
        }
        Icon::Moon => {
            let mut pts: Vec<Pos2> = Vec::new();
            for i in 0..=24 {
                let t = 0.32 + (4.39 - 0.32) * i as f32 / 24.0;
                pts.push(at(11.5 + 8.0 * t.cos(), 12.0 + 8.0 * t.sin()));
            }
            for i in 0..=24 {
                let t = 3.33 + (1.38 - 3.33) * i as f32 / 24.0;
                pts.push(at(15.9 + 7.0 * t.cos(), 7.7 + 7.0 * t.sin()));
            }
            p.add(Shape::closed_line(pts, stroke));
        }
        Icon::Sun => {
            arc(12.0, 12.0, 4.0, 0.0, TAU);
            for i in 0..8 {
                let (s, c) = (i as f32 * TAU / 8.0).sin_cos();
                line(&[
                    (12.0 + 7.0 * c, 12.0 + 7.0 * s),
                    (12.0 + 9.2 * c, 12.0 + 9.2 * s),
                ]);
            }
        }
        Icon::Pin => {
            line(&[(8.5, 4.0), (15.5, 4.0)]);
            line(&[
                (9.5, 4.0),
                (9.0, 10.5),
                (6.5, 13.5),
                (17.5, 13.5),
                (15.0, 10.5),
                (14.5, 4.0),
            ]);
            line(&[(12.0, 13.5), (12.0, 20.0)]);
        }
        Icon::Full => {
            line(&[(4.0, 9.0), (4.0, 4.0), (9.0, 4.0)]);
            line(&[(15.0, 4.0), (20.0, 4.0), (20.0, 9.0)]);
            line(&[(20.0, 15.0), (20.0, 20.0), (15.0, 20.0)]);
            line(&[(9.0, 20.0), (4.0, 20.0), (4.0, 15.0)]);
        }
        Icon::Strip => {
            frame(3.0, 4.0, 21.0, 20.0);
            line(&[(3.0, 14.5), (21.0, 14.5)]);
            line(&[(9.0, 14.5), (9.0, 20.0)]);
            line(&[(15.0, 14.5), (15.0, 20.0)]);
        }
        Icon::Close => {
            line(&[(6.0, 6.0), (18.0, 18.0)]);
            line(&[(18.0, 6.0), (6.0, 18.0)]);
        }
        Icon::Copy => {
            frame(8.0, 8.0, 20.0, 20.5);
            line(&[
                (5.0, 16.0),
                (4.0, 16.0),
                (4.0, 3.5),
                (16.0, 3.5),
                (16.0, 5.0),
            ]);
        }
        Icon::Formats => {
            line(&[
                (14.0, 3.5),
                (5.0, 3.5),
                (5.0, 20.5),
                (19.0, 20.5),
                (19.0, 8.5),
                (14.0, 3.5),
                (14.0, 8.5),
                (19.0, 8.5),
            ]);
            line(&[(8.5, 13.0), (15.5, 13.0)]);
            line(&[(8.5, 16.5), (13.0, 16.5)]);
        }
        Icon::Look => {
            arc(12.0, 12.0, 8.5, 0.0, TAU);
            let half = (0..=24).map(|i| {
                let t = PI / 2.0 + PI * i as f32 / 24.0;
                at(12.0 + 8.5 * t.cos(), 12.0 + 8.5 * t.sin())
            });
            p.add(Shape::convex_polygon(
                half.collect(),
                stroke.color,
                Stroke::NONE,
            ));
        }
        Icon::Options => {
            for (y, knob) in [(6.0, 15.5), (12.0, 8.5), (18.0, 13.5)] {
                line(&[(3.5, y), (knob - 2.3, y)]);
                line(&[(knob + 2.3, y), (20.5, y)]);
                arc(knob, y, 2.3, 0.0, TAU);
            }
        }
        Icon::About => {
            arc(12.0, 12.0, 8.5, 0.0, TAU);
            arc(12.0, 9.7, 2.6, -PI, PI * 0.35);
            line(&[(13.2, 12.0), (12.0, 13.0), (12.0, 14.0)]);
            dot(12.0, 16.8);
        }
    }
}
