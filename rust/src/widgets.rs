use eframe::egui::*;

pub const INK: Color32 = Color32::from_rgb(21, 37, 68);
pub const TEXT: Color32 = Color32::from_rgb(50, 69, 99);
pub const MUTED: Color32 = Color32::from_rgb(100, 116, 144);
pub const LINE: Color32 = Color32::from_rgb(221, 228, 240);
pub const BG: Color32 = Color32::from_rgb(243, 246, 251);
pub const WHITE: Color32 = Color32::WHITE;
pub const BLUE: Color32 = Color32::from_rgb(36, 87, 229);
pub const MINT: Color32 = Color32::from_rgb(74, 231, 198);
pub const GREEN: Color32 = Color32::from_rgb(0, 126, 101);
pub const RED: Color32 = Color32::from_rgb(185, 44, 61);
pub const TINT: Color32 = Color32::from_rgb(234, 241, 255);

pub fn setup(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let folder = std::path::PathBuf::from(
        std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()),
    )
    .join("Fonts");
    let mut bold = Vec::new();
    for (file, family) in [
        ("msyh.ttc", FontFamily::Proportional),
        ("segoeui.ttf", FontFamily::Proportional),
        ("consola.ttf", FontFamily::Monospace),
    ] {
        if let Ok(data) = std::fs::read(folder.join(file)) {
            fonts
                .font_data
                .insert(file.into(), FontData::from_owned(data).into());
            fonts
                .families
                .get_mut(&family)
                .unwrap()
                .insert(0, file.into());
        }
    }
    for file in ["seguisb.ttf", "msyhbd.ttc"] {
        if let Ok(data) = std::fs::read(folder.join(file)) {
            fonts
                .font_data
                .insert(file.into(), FontData::from_owned(data).into());
            bold.push(file.into());
        }
    }
    bold.extend(fonts.families[&FontFamily::Proportional].clone());
    fonts
        .families
        .insert(FontFamily::Name("strong".into()), bold);
    ctx.set_fonts(fonts);
    ctx.set_visuals(Visuals::light());
    ctx.style_mut(|style| {
        style.visuals.selection.bg_fill = Color32::from_rgb(188, 209, 255);
        style.visuals.selection.stroke = Stroke::new(1.5_f32, BLUE);
        style.visuals.override_text_color = Some(INK);
        style.visuals.window_corner_radius = CornerRadius::same(10);
        style.visuals.window_fill = WHITE;
        style.visuals.window_stroke = Stroke::new(1.0_f32, LINE);
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(15.));
    });
}

pub fn box_at(left: f32, top: f32, width: f32, height: f32) -> Rect {
    Rect::from_min_size(pos2(left, top), vec2(width, height))
}

pub fn label(painter: &Painter, at: Pos2, value: &str, size: f32, color: Color32) -> Rect {
    painter.text(
        at,
        Align2::LEFT_CENTER,
        value,
        FontId::proportional(size),
        color,
    )
}

pub fn strong(painter: &Painter, at: Pos2, value: &str, size: f32, color: Color32) -> Rect {
    painter.text(
        at,
        Align2::LEFT_CENTER,
        value,
        FontId::new(size, FontFamily::Name("strong".into())),
        color,
    )
}

pub fn panel(painter: &Painter, rect: Rect) {
    painter.rect_filled(
        rect.translate(vec2(0., 2.)),
        15,
        Color32::from_black_alpha(5),
    );
    painter.rect_filled(rect, 15, WHITE);
    painter.rect_stroke(rect, 15, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
}

#[derive(Clone, Copy)]
pub enum Icon {
    Copy,
    Add,
    Down,
    Arrow,
    Laptop,
    Server,
    Shield,
    Stop,
    Key,
    Upload,
    Download,
    Folder,
}

pub fn icon(painter: &Painter, kind: Icon, at: Pos2, scale: f32, color: Color32) {
    let point = |left: f32, top: f32| at + vec2(left, top) * scale;
    let pen = Stroke::new(1.6 * scale, color);
    let line = |points: &[(f32, f32)]| {
        painter.add(Shape::line(
            points.iter().map(|&(left, top)| point(left, top)).collect(),
            pen,
        ));
    };
    let border = |left, top, right, bottom, radius| {
        painter.rect_stroke(
            Rect::from_min_max(point(left, top), point(right, bottom)),
            radius,
            pen,
            StrokeKind::Middle,
        );
    };
    match kind {
        Icon::Copy => {
            border(-4., -4., 7., 8., 2);
            line(&[(-6., 4.), (-8., 4.), (-8., -8.), (3., -8.), (3., -6.)]);
        }
        Icon::Add => {
            line(&[(-6., 0.), (6., 0.)]);
            line(&[(0., -6.), (0., 6.)]);
        }
        Icon::Down => line(&[(-5., -2.), (0., 3.), (5., -2.)]),
        Icon::Arrow => {
            line(&[(-8., 0.), (8., 0.)]);
            line(&[(2., -6.), (8., 0.), (2., 6.)]);
        }
        Icon::Laptop => {
            border(-8., -7., 8., 4., 2);
            line(&[(-10., 7.), (10., 7.)]);
        }
        Icon::Server => {
            for top in [-8., 1.] {
                border(-8., top, 8., top + 7., 2);
                painter.circle_filled(point(-4.5, top + 3.5), scale, color);
            }
        }
        Icon::Shield => {
            line(&[
                (0., -9.),
                (7., -6.),
                (7., 0.),
                (5., 5.),
                (0., 9.),
                (-5., 5.),
                (-7., 0.),
                (-7., -6.),
                (0., -9.),
            ]);
            line(&[(-3., 0.), (-1., 2.), (3., -2.)]);
        }
        Icon::Stop => {
            painter.rect_filled(
                Rect::from_center_size(at, Vec2::splat(10. * scale)),
                2,
                color,
            );
        }
        Icon::Key => {
            painter.circle_stroke(point(3., -3.), 5.3 * scale, pen);
            line(&[(-1., 1.), (-8., 8.), (-8., 5.), (-5., 5.)]);
            painter.circle_filled(point(4., -4.), scale, color);
        }
        Icon::Upload | Icon::Download => {
            let dir = if matches!(kind, Icon::Upload) {
                -1.
            } else {
                1.
            };
            line(&[(0., -7. * dir), (0., 7. * dir)]);
            line(&[(-5., 2. * dir), (0., 7. * dir), (5., 2. * dir)]);
        }
        Icon::Folder => {
            line(&[
                (-8., 6.),
                (-8., -6.),
                (-2., -6.),
                (0., -4.),
                (8., -4.),
                (8., 6.),
                (-8., 6.),
            ]);
            line(&[(-7., -1.), (7., -1.)]);
        }
    }
}

pub fn action(
    ui: &mut Ui,
    rect: Rect,
    text: &str,
    glyph: Option<Icon>,
    color: Color32,
    filled: bool,
    enabled: bool,
) -> bool {
    let response = ui.allocate_rect(
        rect,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hovered = enabled && response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let background = match (filled, enabled) {
        (true, true) if response.is_pointer_button_down_on() => Color32::from_rgb(18, 59, 175),
        (true, true) if hovered => Color32::from_rgb(22, 72, 208),
        (true, true) => color,
        (true, false) => Color32::from_rgb(221, 229, 241),
        (false, true) if hovered && color == RED => Color32::from_rgb(255, 231, 234),
        (false, true) if hovered => TINT,
        _ => Color32::TRANSPARENT,
    };
    let ink = if !enabled {
        MUTED
    } else if filled {
        WHITE
    } else {
        color
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 9, background);
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.),
            10,
            Stroke::new(1.5_f32, BLUE),
            StrokeKind::Outside,
        );
    }
    let font = FontId::new(
        if filled { 15. } else { 14. },
        FontFamily::Name("strong".into()),
    );
    let galley = painter.layout_no_wrap(text.to_owned(), font, ink);
    let spacing = if glyph.is_some() { 23. } else { 0. };
    let start = rect.center() - vec2((galley.size().x + spacing) / 2., 0.);
    if let Some(glyph) = glyph {
        icon(painter, glyph, start + vec2(8., 0.), 0.91, ink);
    }
    let origin = start + vec2(spacing, -galley.size().y / 2.);
    painter.galley(origin, galley, ink);
    enabled && response.clicked()
}

pub fn input(
    ui: &mut Ui,
    rect: Rect,
    value: &mut String,
    hint: &str,
    password: bool,
    enabled: bool,
) -> bool {
    let id = ui.id().with(if password { "pair" } else { "ports" });
    let focused = enabled && ui.memory(|memory| memory.has_focus(id));
    let painter = ui.painter();
    painter.rect_filled(rect, 9, if enabled { WHITE } else { BG });
    painter.rect_stroke(
        rect,
        9,
        if focused {
            Stroke::new(1.6_f32, BLUE)
        } else {
            Stroke::new(1.0_f32, LINE)
        },
        StrokeKind::Inside,
    );
    let left = if password {
        icon(
            painter,
            Icon::Key,
            rect.left_center() + vec2(22., 0.),
            1.,
            MUTED,
        );
        43.
    } else {
        14.
    };
    let inner = Rect::from_min_max(rect.min + vec2(left, 0.), rect.max - vec2(11., 0.));
    let edit = TextEdit::singleline(value)
        .id(id)
        .font(FontId::proportional(15.))
        .password(password)
        .hint_text(RichText::new(hint).color(MUTED))
        .frame(false)
        .desired_width(inner.width())
        .vertical_align(Align::Center)
        .margin(0)
        .interactive(enabled)
        .text_color(if enabled { INK } else { MUTED })
        .char_limit(if password { 8192 } else { 512 });
    let result = ui.put(inner, edit);
    if enabled
        && ui.rect_contains_pointer(rect)
        && ui.input(|input| input.pointer.primary_clicked())
    {
        result.request_focus();
    }
    enabled && result.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter))
}

pub fn diagram(painter: &Painter, rect: Rect, connected: bool) {
    let painter = painter.with_clip_rect(rect);
    let center = rect.center();
    for column in -10..=10 {
        for row in -3..=3 {
            painter.circle_filled(
                center + vec2(column as f32 * 15., row as f32 * 15.),
                1.,
                Color32::from_white_alpha(32),
            );
        }
    }
    for side in [-1., 1.] {
        for step in 3..=9 {
            let origin = center + vec2(step as f32 * 8. * side, 0.);
            let color = if connected {
                MINT
            } else {
                Color32::from_rgb(131, 164, 247)
            };
            painter.line_segment(
                [origin, origin + vec2(4. * side, 0.)],
                Stroke::new(2.0_f32, color),
            );
        }
        let node = center + vec2(103. * side, 0.);
        let frame = Rect::from_center_size(node, Vec2::splat(52.));
        painter.rect_filled(frame, 14, Color32::from_rgb(53, 82, 157));
        painter.rect_stroke(
            frame,
            14,
            Stroke::new(1.2_f32, Color32::from_rgb(118, 155, 242)),
            StrokeKind::Inside,
        );
        icon(
            &painter,
            if side < 0. {
                Icon::Laptop
            } else {
                Icon::Server
            },
            node,
            1.35,
            WHITE,
        );
    }
    painter.circle_filled(center, 20., Color32::from_rgb(25, 56, 111));
    painter.circle_stroke(
        center,
        20.,
        Stroke::new(1.0_f32, Color32::from_rgb(72, 133, 184)),
    );
    icon(&painter, Icon::Shield, center, 1.1, MINT);
}
