use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Repo,
    Branch,
    Sync,
    ArrowUp,
    ArrowDown,
    ChevronDown,
    ChevronRight,
    Trash,
    Archive,
    Folder,
    Terminal,
    ExternalLink,
    Settings,
    Sun,
    Moon,
    Alert,
    Check,
    X,
    Code,
}

pub fn paint_icon(painter: &Painter, icon: Icon, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let stroke = Stroke::new((s * 0.11).clamp(1.2, 1.8), color);

    let pt = |nx: f32, ny: f32| -> Pos2 { pos2(c.x + (nx - 0.5) * s, c.y + (ny - 0.5) * s) };

    match icon {
        Icon::Repo => {
            let book = Rect::from_min_max(pt(0.18, 0.12), pt(0.84, 0.88));
            painter.rect_stroke(book, 2.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([pt(0.32, 0.14), pt(0.32, 0.86)], stroke);
            painter.line_segment([pt(0.18, 0.68), pt(0.84, 0.68)], stroke);
        }
        Icon::Branch => {
            let r = s * 0.11;
            painter.circle_stroke(pt(0.30, 0.24), r, stroke);
            painter.circle_stroke(pt(0.30, 0.76), r, stroke);
            painter.circle_stroke(pt(0.72, 0.34), r, stroke);
            painter.line_segment([pt(0.30, 0.35), pt(0.30, 0.65)], stroke);
            painter.line_segment([pt(0.72, 0.45), pt(0.72, 0.56)], stroke);
            painter.line_segment([pt(0.72, 0.56), pt(0.30, 0.66)], stroke);
        }
        Icon::Sync => {
            let r = s * 0.32;
            paint_arc(painter, c, r, -2.5, -0.3, stroke);
            paint_arc(painter, c, r, 0.65, 2.85, stroke);
            // Small arrowheads at ends of arcs.
            painter.line_segment([pt(0.78, 0.24), pt(0.82, 0.42)], stroke);
            painter.line_segment([pt(0.64, 0.38), pt(0.82, 0.42)], stroke);
            painter.line_segment([pt(0.22, 0.76), pt(0.18, 0.58)], stroke);
            painter.line_segment([pt(0.36, 0.62), pt(0.18, 0.58)], stroke);
        }
        Icon::ArrowUp => {
            painter.line_segment([pt(0.50, 0.82), pt(0.50, 0.20)], stroke);
            painter.line_segment([pt(0.24, 0.44), pt(0.50, 0.18)], stroke);
            painter.line_segment([pt(0.76, 0.44), pt(0.50, 0.18)], stroke);
        }
        Icon::ArrowDown => {
            painter.line_segment([pt(0.50, 0.18), pt(0.50, 0.80)], stroke);
            painter.line_segment([pt(0.24, 0.56), pt(0.50, 0.82)], stroke);
            painter.line_segment([pt(0.76, 0.56), pt(0.50, 0.82)], stroke);
        }
        Icon::ChevronDown => {
            painter.line_segment([pt(0.24, 0.38), pt(0.50, 0.64)], stroke);
            painter.line_segment([pt(0.76, 0.38), pt(0.50, 0.64)], stroke);
        }
        Icon::ChevronRight => {
            painter.line_segment([pt(0.38, 0.24), pt(0.64, 0.50)], stroke);
            painter.line_segment([pt(0.38, 0.76), pt(0.64, 0.50)], stroke);
        }
        Icon::Trash => {
            painter.line_segment([pt(0.18, 0.28), pt(0.82, 0.28)], stroke);
            painter.line_segment([pt(0.38, 0.18), pt(0.62, 0.18)], stroke);
            let body = Rect::from_min_max(pt(0.26, 0.28), pt(0.74, 0.84));
            painter.rect_stroke(body, 1.5, stroke, egui::StrokeKind::Inside);
            painter.line_segment([pt(0.42, 0.42), pt(0.42, 0.72)], stroke);
            painter.line_segment([pt(0.58, 0.42), pt(0.58, 0.72)], stroke);
        }
        Icon::Archive => {
            let lid = Rect::from_min_max(pt(0.14, 0.18), pt(0.86, 0.36));
            let box_r = Rect::from_min_max(pt(0.20, 0.36), pt(0.80, 0.82));
            painter.rect_stroke(lid, 1.0, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(box_r, 1.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([pt(0.40, 0.54), pt(0.60, 0.54)], stroke);
        }
        Icon::Folder => {
            let pts = vec![
                pt(0.14, 0.26),
                pt(0.42, 0.26),
                pt(0.50, 0.36),
                pt(0.86, 0.36),
                pt(0.86, 0.80),
                pt(0.14, 0.80),
            ];
            painter.add(Shape::closed_line(pts, stroke));
        }
        Icon::Terminal => {
            let box_r = Rect::from_min_max(pt(0.14, 0.20), pt(0.86, 0.80));
            painter.rect_stroke(box_r, 2.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([pt(0.28, 0.40), pt(0.42, 0.52)], stroke);
            painter.line_segment([pt(0.42, 0.52), pt(0.28, 0.64)], stroke);
            painter.line_segment([pt(0.48, 0.64), pt(0.70, 0.64)], stroke);
        }
        Icon::ExternalLink => {
            painter.line_segment([pt(0.46, 0.22), pt(0.20, 0.22)], stroke);
            painter.line_segment([pt(0.20, 0.22), pt(0.20, 0.80)], stroke);
            painter.line_segment([pt(0.20, 0.80), pt(0.78, 0.80)], stroke);
            painter.line_segment([pt(0.78, 0.80), pt(0.78, 0.54)], stroke);
            painter.line_segment([pt(0.46, 0.54), pt(0.82, 0.18)], stroke);
            painter.line_segment([pt(0.58, 0.18), pt(0.82, 0.18)], stroke);
            painter.line_segment([pt(0.82, 0.18), pt(0.82, 0.42)], stroke);
        }
        Icon::Settings => {
            painter.circle_stroke(c, s * 0.16, stroke);
            for k in 0..8 {
                let a = (k as f32) * std::f32::consts::FRAC_PI_4;
                let dir = vec2(a.cos(), a.sin());
                painter.line_segment([c + dir * (s * 0.24), c + dir * (s * 0.36)], stroke);
            }
        }
        Icon::Sun => {
            painter.circle_stroke(c, s * 0.18, stroke);
            for k in 0..8 {
                let a = (k as f32) * std::f32::consts::FRAC_PI_4;
                let dir = vec2(a.cos(), a.sin());
                painter.line_segment([c + dir * (s * 0.28), c + dir * (s * 0.38)], stroke);
            }
        }
        Icon::Moon => {
            paint_arc(painter, c, s * 0.30, 0.4, 4.9, stroke);
            paint_arc(
                painter,
                c + vec2(s * 0.12, -s * 0.10),
                s * 0.24,
                0.7,
                4.2,
                stroke,
            );
        }
        Icon::Alert => {
            let pts = vec![pt(0.50, 0.16), pt(0.86, 0.82), pt(0.14, 0.82)];
            painter.add(Shape::closed_line(pts, stroke));
            painter.line_segment([pt(0.50, 0.40), pt(0.50, 0.60)], stroke);
            painter.circle_filled(pt(0.50, 0.71), s * 0.05, color);
        }
        Icon::Check => {
            painter.line_segment([pt(0.20, 0.54), pt(0.42, 0.74)], stroke);
            painter.line_segment([pt(0.42, 0.74), pt(0.82, 0.28)], stroke);
        }
        Icon::X => {
            painter.line_segment([pt(0.24, 0.24), pt(0.76, 0.76)], stroke);
            painter.line_segment([pt(0.76, 0.24), pt(0.24, 0.76)], stroke);
        }
        Icon::Code => {
            painter.line_segment([pt(0.36, 0.30), pt(0.16, 0.50)], stroke);
            painter.line_segment([pt(0.16, 0.50), pt(0.36, 0.70)], stroke);
            painter.line_segment([pt(0.64, 0.30), pt(0.84, 0.50)], stroke);
            painter.line_segment([pt(0.84, 0.50), pt(0.64, 0.70)], stroke);
            painter.line_segment([pt(0.55, 0.24), pt(0.45, 0.76)], stroke);
        }
    }
}

fn paint_arc(painter: &Painter, center: Pos2, radius: f32, start: f32, end: f32, stroke: Stroke) {
    let steps = 12;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let t = start + (end - start) * (i as f32 / steps as f32);
            center + Vec2::new(t.cos() * radius, t.sin() * radius)
        })
        .collect();
    painter.add(Shape::line(pts, stroke));
}

pub fn paint_status_badge(
    painter: &Painter,
    rect: Rect,
    badge: &str,
    color: Color32,
) {
    let stroke = Stroke::new(1.2_f32, color);
    painter.rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Inside);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        badge,
        egui::FontId::proportional(10.0),
        color,
    );
}
