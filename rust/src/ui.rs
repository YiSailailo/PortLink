use super::{App, Command, widgets::*};
use eframe::egui::*;

fn speed(value: f64) -> String {
    if value >= 1048576. {
        format!("{:.1} MB/s", value / 1048576.)
    } else if value >= 1024. {
        format!("{:.1} KB/s", value / 1024.)
    } else {
        format!("{value:.0} B/s")
    }
}

fn banner(painter: &Painter, rect: Rect) {
    let left = Color32::from_rgb(17, 35, 74);
    let right = Color32::from_rgb(34, 67, 145);
    painter
        .with_clip_rect(rect.with_max_x(rect.center().x))
        .rect_filled(rect, 16, left);
    painter
        .with_clip_rect(rect.with_min_x(rect.center().x))
        .rect_filled(rect, 16, right);
    let middle = rect.shrink2(vec2(16., 0.));
    let mut mesh = Mesh::default();
    for (point, color) in [
        (middle.left_top(), left),
        (middle.right_top(), right),
        (middle.right_bottom(), right),
        (middle.left_bottom(), left),
    ] {
        mesh.colored_vertex(point, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.update_session(ctx);
        self.draw(ctx);
    }
}

impl App {
    pub(crate) fn draw(&mut self, ctx: &Context) {
        CentralPanel::default()
            .frame(Frame::NONE.fill(BG))
            .show(ctx, |ui| {
                let available = ui.max_rect();
                let width = (available.width() - 48.).clamp(624., 1000.);
                let left = available.center().x - width / 2.;
                let top = available.top();
                let header = box_at(left, top, width, 74.);
                self.header(ui, header);
                let body = box_at(left, top + 94., width, available.height() - 94.);
                self.connection(ui, box_at(left, body.top(), width, 170.));
                let lower = box_at(
                    left,
                    body.top() + 191.,
                    width,
                    (body.height() - 247.).max(228.),
                );
                if self.provider {
                    self.sharing(ui, lower);
                } else {
                    self.mappings(ui, lower);
                }
                let footer = box_at(left, lower.bottom() + 10., width, 34.);
                self.footer(ui, footer);
            });
    }
}

impl App {
    fn header(&mut self, ui: &mut Ui, rect: Rect) {
        let painter = ui.painter().clone();
        let strip = Rect::from_min_max(
            ui.max_rect().min,
            pos2(ui.max_rect().right(), rect.bottom()),
        );
        painter.rect_filled(strip, 0, WHITE);
        painter.hline(strip.x_range(), strip.bottom(), Stroke::new(1.0_f32, LINE));
        let mark = Rect::from_center_size(rect.left_center() + vec2(19., 0.), Vec2::splat(38.));
        let image = Image::new(egui_logo(ui.ctx()));
        image.paint_at(ui, mark);
        let brand = strong(
            &painter,
            rect.left_center() + vec2(50., -1.),
            "PortLink",
            24.,
            INK,
        );
        let divider = brand.right() + 17.;
        painter.vline(
            divider,
            rect.center().y - 9. ..=rect.center().y + 9.,
            Stroke::new(1.0_f32, LINE),
        );
        label(
            &painter,
            pos2(divider + 15., rect.center().y),
            "TCP 端口映射",
            14.,
            MUTED,
        );
        let buttons = Rect::from_center_size(rect.right_center() - vec2(130., 0.), vec2(260., 44.));
        painter.rect_filled(buttons, 12, BG);
        for (provider, title, glyph, offset) in [
            (false, "A  接收端", Icon::Laptop, 4.),
            (true, "B  共享端", Icon::Server, 132.),
        ] {
            let tab = box_at(buttons.left() + offset, buttons.top() + 4., 124., 36.);
            let selected = self.provider == provider;
            let disabled = self.session.is_some();
            let response = ui.allocate_rect(
                tab,
                if disabled {
                    Sense::hover()
                } else {
                    Sense::click()
                },
            );
            if selected {
                painter.rect_filled(
                    tab.translate(vec2(0., 1.)),
                    9,
                    Color32::from_black_alpha(12),
                );
                painter.rect_filled(tab, 9, WHITE);
                painter.rect_stroke(tab, 9, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
            }
            let color = if selected || response.hovered() && !disabled {
                BLUE
            } else {
                MUTED
            };
            icon(
                &painter,
                glyph,
                tab.left_center() + vec2(25., 0.),
                0.87,
                color,
            );
            strong(
                &painter,
                tab.left_center() + vec2(43., -0.5),
                title,
                14.,
                color,
            );
            if !disabled {
                if response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !selected {
                    self.provider = provider;
                    self.notice = None;
                }
            } else if !selected {
                response.on_hover_text("请先结束当前会话，再切换角色。");
            }
        }
    }

    fn connection(&mut self, ui: &mut Ui, rect: Rect) {
        let painter = ui.painter().clone();
        banner(&painter, rect);
        let active = self.session.is_some();
        let ready = !self.invite.is_empty();
        let (title, description) = if self.stopping {
            ("正在停止", "正在关闭连接并释放端口…".to_string())
        } else if self.provider {
            if self.peer {
                (
                    "A 已连接",
                    format!(
                        "已允许对方访问本机的 {} 个 TCP 端口。",
                        self.remote_ports.len()
                    ),
                )
            } else if ready && !self.online {
                (
                    "等待直连",
                    "中继暂不可用，可尝试直连或等待配对码刷新。".into(),
                )
            } else if ready {
                ("正在共享", "配对码已就绪，等待 A 电脑连接。".into())
            } else if active {
                ("准备共享", "正在连接中继，准备生成配对码…".into())
            } else {
                (
                    "共享本机端口",
                    "只填写允许 A 访问的端口，多个端口用逗号分隔。".into(),
                )
            }
        } else if self.peer {
            if self.rules.is_empty() {
                (
                    "已连接到 B",
                    "还没有映射。选择服务端口，填写本地端口并添加。".into(),
                )
            } else {
                (
                    "已连接到 B",
                    format!(
                        "正在监听 {} 个本地端口，可复制下方地址使用。",
                        self.rules.len()
                    ),
                )
            }
        } else if active {
            ("正在连接 B", "正在验证配对码，请保持 B 电脑在线…".into())
        } else {
            (
                "连接到 B 电脑",
                "先在 B 开启共享，再将配对码粘贴到这里。".into(),
            )
        };
        let origin = rect.min + vec2(24., 0.);
        let heading = strong(&painter, origin + vec2(0., 36.), title, 23., WHITE);
        let status = if self.stopping {
            "停止中".into()
        } else if self.peer {
            match self.path {
                Some((direct, ms)) => {
                    format!("{}  ·  {ms} ms", if direct { "直连" } else { "中继" })
                }
                None => "已连接".into(),
            }
        } else if ready {
            "共享中".into()
        } else if active {
            "连接中".into()
        } else {
            "未连接".into()
        };
        let tag_color = if self.peer || ready {
            MINT
        } else {
            Color32::from_rgb(203, 218, 255)
        };
        let tag = heading.right_center() + vec2(16., 1.);
        let galley = painter.layout_no_wrap(status, FontId::proportional(13.), tag_color);
        let plate = box_at(tag.x, tag.y - 13., galley.size().x + 34., 26.);
        painter.rect_filled(plate, 13, Color32::from_white_alpha(22));
        painter.circle_filled(tag + vec2(13., 0.), 3.4, tag_color);
        painter.galley(tag + vec2(23., -galley.size().y / 2.), galley, tag_color);
        label(
            &painter,
            origin + vec2(0., 72.),
            &description,
            14.,
            Color32::from_rgb(196, 212, 244),
        );
        diagram(
            &painter,
            box_at(rect.right() - 307., rect.top() + 6., 293., 90.),
            self.peer,
        );
        let row = box_at(origin.x, rect.bottom() - 67., rect.width() - 48., 44.);
        let button = box_at(row.right() - 131., row.top(), 131., row.height());
        let field = box_at(row.left(), row.top(), row.width() - 143., row.height());
        if active {
            painter.rect_filled(field, 9, Color32::from_white_alpha(20));
            let (glyph, text) = if self.provider {
                (
                    Icon::Server,
                    format!(
                        "允许的端口     {}",
                        self.remote_ports
                            .iter()
                            .map(u16::to_string)
                            .collect::<Vec<_>>()
                            .join("  /  ")
                    ),
                )
            } else {
                (
                    Icon::Shield,
                    if self.peer {
                        "端到端加密连接已建立"
                    } else {
                        "正在与共享端建立加密连接"
                    }
                    .to_owned(),
                )
            };
            icon(
                &painter,
                glyph,
                field.left_center() + vec2(21., 0.),
                1.,
                MINT,
            );
            let clipped = painter.with_clip_rect(field.shrink2(vec2(12., 0.)));
            label(
                &clipped,
                field.left_center() + vec2(41., 0.),
                &text,
                14.,
                WHITE,
            );
            painter.rect_filled(button, 9, Color32::from_white_alpha(240));
            let caption = if self.peer && !self.provider {
                "断开连接"
            } else if self.provider {
                "停止共享"
            } else {
                "取消连接"
            };
            if action(
                ui,
                button,
                caption,
                Some(Icon::Stop),
                RED,
                false,
                !self.stopping,
            ) {
                self.send(Command::Stop);
            }
        } else {
            let enter = if self.provider {
                input(
                    ui,
                    field,
                    &mut self.share_ports,
                    "输入服务端口，例如 7890, 8080",
                    false,
                    true,
                )
            } else {
                let mut edit = field;
                edit.max.x -= 78.;
                let paste = box_at(edit.right() + 8., edit.top(), 70., edit.height());
                painter.rect_filled(paste, 9, TINT);
                if action(ui, paste, "粘贴", None, BLUE, false, true) {
                    match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text()) {
                        Ok(text) if text.trim().starts_with("PL1.") && text.len() <= 8192 => {
                            self.code = text.trim().into();
                            self.notice = None;
                        }
                        _ => self.notify("剪贴板中没有有效的 PortLink 配对码。", true),
                    }
                }
                input(ui, edit, &mut self.code, "来自 B 的配对码", true, true)
            };
            if action(
                ui,
                button,
                if self.provider {
                    "开始共享"
                } else {
                    "连接 B"
                },
                Some(Icon::Arrow),
                BLUE,
                true,
                true,
            ) || enter
            {
                self.start();
            }
        }
    }

    fn summary(&self, ui: &mut Ui, rect: Rect, title: &str, count: usize) {
        let painter = ui.painter();
        let heading = strong(painter, rect.min + vec2(0., 14.), title, 18., INK);
        let tag = Rect::from_center_size(heading.right_center() + vec2(25., 1.), vec2(30., 23.));
        painter.rect_filled(tag, 9, TINT);
        painter.text(
            tag.center(),
            Align2::CENTER_CENTER,
            count.to_string(),
            FontId::proportional(14.),
            BLUE,
        );
        for (index, glyph, color, offset) in [
            (0, Icon::Upload, BLUE, 221.),
            (1, Icon::Download, GREEN, 100.),
        ] {
            let origin = rect.right_top() + vec2(-offset, 14.);
            icon(painter, glyph, origin, 0.92, color);
            let value = if self.peer {
                speed(self.traffic.speed[index])
            } else {
                "—  B/s".into()
            };
            label(painter, origin + vec2(15., 0.), &value, 14., TEXT);
        }
    }

    fn mappings(&mut self, ui: &mut Ui, rect: Rect) {
        self.summary(ui, rect, "端口映射", self.rules.len());
        let panel_rect = rect.with_min_y(rect.top() + 43.);
        let painter = ui.painter().clone();
        panel(&painter, panel_rect);
        let row = panel_rect.shrink2(vec2(21., 0.));
        let width = (row.width() - 188.) / 2.;
        let field = box_at(row.left(), row.top() + 42., width, 41.);
        let local = field.translate(vec2(width + 48., 0.));
        let button = box_at(local.right() + 14., field.top(), 126., 41.);
        let editable = self.peer && !self.stopping;
        strong(
            &painter,
            field.left_top() - vec2(0., 17.),
            "B 服务端口",
            14.,
            TEXT,
        );
        strong(
            &painter,
            local.left_top() - vec2(0., 17.),
            "A 本地端口",
            14.,
            TEXT,
        );
        icon(
            &painter,
            Icon::Arrow,
            field.right_center() + vec2(24., 0.),
            0.9,
            MUTED,
        );
        painter.rect_filled(field, 9, if editable { WHITE } else { BG });
        let pick = ui.allocate_rect(
            field,
            if editable {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let highlighted = editable && pick.hovered();
        painter.rect_stroke(
            field,
            9,
            Stroke::new(1.0_f32, if highlighted { BLUE } else { LINE }),
            StrokeKind::Inside,
        );
        let prompt = if self.peer {
            self.remote.to_string()
        } else {
            "连接后选择".into()
        };
        label(
            &painter,
            field.left_center() + vec2(14., 0.),
            &prompt,
            15.,
            if self.peer { INK } else { MUTED },
        );
        icon(
            &painter,
            Icon::Down,
            field.right_center() - vec2(21., 0.),
            0.9,
            MUTED,
        );
        if editable {
            let response = pick.on_hover_cursor(CursorIcon::PointingHand);
            Popup::menu(&response).width(field.width()).show(|ui| {
                ScrollArea::vertical().max_height(180.).show(ui, |ui| {
                    for &port in &self.remote_ports {
                        if ui
                            .selectable_label(self.remote == port, port.to_string())
                            .clicked()
                        {
                            self.remote = port;
                            self.local = port.to_string();
                            ui.close();
                        }
                    }
                });
            });
        }
        let enter = input(ui, local, &mut self.local, "例如 8090", false, editable);
        if action(
            ui,
            button,
            "添加映射",
            Some(Icon::Add),
            BLUE,
            true,
            editable && !self.busy,
        ) || enter && !self.busy
        {
            self.add();
        }
        let split = panel_rect.top() + 102.;
        painter.hline(panel_rect.x_range(), split, Stroke::new(1.0_f32, LINE));
        let list = Rect::from_min_max(
            pos2(row.left(), split + 5.),
            row.right_bottom() - vec2(0., 6.),
        );
        if self.rules.is_empty() && list.height() < 110. {
            painter.text(
                list.center(),
                Align2::CENTER_CENTER,
                if self.peer {
                    "选择 B 的端口并添加映射"
                } else {
                    "连接后即可添加端口映射"
                },
                FontId::proportional(14.),
                MUTED,
            );
        } else if self.rules.is_empty() {
            let center = list.center();
            let mark = center - vec2(0., 24.);
            painter.circle_filled(mark, 21., TINT);
            icon(&painter, Icon::Folder, mark, 1.19, BLUE);
            painter.text(
                center + vec2(0., 14.),
                Align2::CENTER_CENTER,
                "暂无映射",
                FontId::new(16., FontFamily::Name("strong".into())),
                TEXT,
            );
            let hint = if self.peer {
                "添加映射后，即可通过本机地址访问 B 的服务"
            } else {
                "连接 B 后，在上方添加第一条端口映射"
            };
            painter.text(
                center + vec2(0., 40.),
                Align2::CENTER_CENTER,
                hint,
                FontId::proportional(14.),
                MUTED,
            );
        } else {
            let mut copy = None;
            let mut stop = None;
            ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
                ScrollArea::vertical()
                    .id_salt("mappings")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (&local, &remote) in &self.rules {
                            let (_, line) = ui.allocate_space(vec2(ui.available_width(), 55.));
                            let origin = line.left_center();
                            let target = origin + vec2(line.width() * 0.32, 0.);
                            let visible = ui.painter().clone();
                            visible.text(
                                origin,
                                Align2::LEFT_CENTER,
                                format!("A  127.0.0.1:{local}"),
                                FontId::monospace(14.),
                                INK,
                            );
                            icon(&visible, Icon::Arrow, target - vec2(28., 0.), 0.83, MUTED);
                            visible.text(
                                target,
                                Align2::LEFT_CENTER,
                                format!("B  127.0.0.1:{remote}"),
                                FontId::monospace(14.),
                                TEXT,
                            );
                            let badge = line.right_center() - vec2(203., 0.);
                            visible.circle_filled(badge, 3.5, GREEN);
                            label(&visible, badge + vec2(10., 0.), "监听中", 13., GREEN);
                            let area = Rect::from_center_size(
                                line.right_center() - vec2(110., 0.),
                                vec2(72., 32.),
                            );
                            if action(ui, area, "复制", Some(Icon::Copy), BLUE, false, true) {
                                copy = Some(local);
                            }
                            if action(
                                ui,
                                area.translate(vec2(75., 0.)),
                                "停止",
                                Some(Icon::Stop),
                                RED,
                                false,
                                !self.busy && !self.stopping,
                            ) {
                                stop = Some(local);
                            }
                        }
                    });
            });
            if let Some(local) = copy {
                self.copy(format!("127.0.0.1:{local}"), "已复制 A 的本地访问地址");
            }
            if let Some(local) = stop {
                self.send(Command::Remove(local));
            }
        }
    }

    fn sharing(&mut self, ui: &mut Ui, rect: Rect) {
        self.summary(ui, rect, "共享端口", self.remote_ports.len());
        let card = rect.with_min_y(rect.top() + 43.);
        panel(ui.painter(), card);
        let origin = card.min + vec2(24., 0.);
        let ready = !self.invite.is_empty();
        let painter = ui.painter().clone();
        strong(&painter, origin + vec2(0., 29.), "设备配对码", 16., INK);
        let field = box_at(origin.x, origin.y + 52., card.width() - 195., 43.);
        painter.rect_filled(field, 9, BG);
        icon(
            &painter,
            Icon::Key,
            field.left_center() + vec2(22., 0.),
            0.98,
            if ready { BLUE } else { MUTED },
        );
        let text = if ready {
            "PL1   ••••  ••••  ••••  ••••"
        } else {
            "开始共享后自动生成"
        };
        label(
            &painter,
            field.left_center() + vec2(45., 0.),
            text,
            15.,
            if ready { TEXT } else { MUTED },
        );
        let button = box_at(field.right() + 12., field.top(), 135., field.height());
        if action(
            ui,
            button,
            "复制配对码",
            Some(Icon::Copy),
            BLUE,
            true,
            ready && !self.stopping,
        ) {
            self.copy(
                self.invite.clone(),
                "已复制配对码，请通过可信渠道发送给 A。",
            );
        }
        label(
            &painter,
            origin + vec2(0., 121.),
            "持码者可以访问共享端口。停止共享后，当前配对码立即失效。",
            14.,
            MUTED,
        );
        painter.hline(
            card.x_range(),
            card.top() + 146.,
            Stroke::new(1.0_f32, LINE),
        );
        let area = Rect::from_min_max(origin + vec2(0., 158.), card.right_bottom() - vec2(20., 8.));
        if self.remote_ports.is_empty() {
            let middle = area.center();
            icon(&painter, Icon::Server, middle - vec2(120., 0.), 1., MUTED);
            label(
                &painter,
                middle - vec2(98., 0.),
                "当前没有对外共享的本机端口",
                14.,
                MUTED,
            );
        } else {
            ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
                ScrollArea::vertical().id_salt("shared").show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for port in &self.remote_ports {
                            Frame::new()
                                .fill(TINT)
                                .inner_margin(Margin::symmetric(12, 7))
                                .corner_radius(8)
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!("127.0.0.1:{port}"))
                                            .monospace()
                                            .size(14.)
                                            .color(BLUE),
                                    );
                                });
                        }
                    });
                });
            });
        }
    }

    fn footer(&self, ui: &Ui, rect: Rect) {
        let painter = ui.painter();
        if let Some((text, error, _)) = &self.notice {
            let color = if *error { RED } else { TEXT };
            painter.circle_filled(
                rect.left_center() + vec2(6., 0.),
                3.6,
                if *error { RED } else { BLUE },
            );
            label(
                painter,
                rect.left_center() + vec2(19., 0.),
                text,
                14.,
                color,
            );
        } else {
            icon(
                painter,
                Icon::Shield,
                rect.left_center() + vec2(10., 0.),
                0.94,
                GREEN,
            );
            let caption = if self.provider {
                "仅共享指定的本机 TCP 端口，同一时间只允许一台 A 连接"
            } else {
                "仅本机可访问映射地址，关闭软件后所有映射停止"
            };
            label(
                painter,
                rect.left_center() + vec2(28., 0.),
                caption,
                13.,
                MUTED,
            );
            painter.text(
                rect.right_center(),
                Align2::RIGHT_CENTER,
                "PortLink  2.0",
                FontId::proportional(13.),
                MUTED,
            );
        }
    }
}

fn egui_logo(ctx: &Context) -> (TextureId, Vec2) {
    let id = Id::new("portlink-icon");
    let image = ctx.data_mut(|data| data.get_temp::<TextureHandle>(id));
    let texture = image.unwrap_or_else(|| {
        let pixels = include_bytes!(concat!(env!("OUT_DIR"), "/portlink.rgba"));
        let image = ColorImage::from_rgba_unmultiplied([64, 64], pixels);
        let texture = ctx.load_texture("PortLink", image, TextureOptions::LINEAR);
        ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
        texture
    });
    (texture.id(), vec2(38., 38.))
}
