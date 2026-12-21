use crate::{Command, Config, Event};
use std::io::{self, Write};

pub fn run() -> bool {
    let args: Vec<_> = std::env::args().collect();
    let (config, mapping) = match args.get(1).map(String::as_str) {
        Some("--test-ui") => {
            check_ui();
            return true;
        }
        Some("--test-provider") => (Config::Provider(vec![args[2].parse().unwrap()]), None),
        Some("--test-receiver") => {
            let mut code = String::new();
            io::stdin().read_line(&mut code).unwrap();
            (
                Config::Receiver(code.trim().to_owned()),
                Some((args[2].parse().unwrap(), args[3].parse().unwrap())),
            )
        }
        _ => return false,
    };
    let (events, rx) = std::sync::mpsc::channel();
    let (tx, commands) = tokio::sync::mpsc::unbounded_channel();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.spawn(crate::network::run_local(config, commands, events));
    while let Ok(event) = rx.recv() {
        match event {
            Event::Code(code, _) => println!("{code}"),
            Event::Ready(_) => {
                let (local, remote) = mapping.unwrap();
                tx.send(Command::Add(local, remote)).unwrap();
            }
            Event::Added(..) => println!("READY"),
            Event::Error(error) => panic!("{error}"),
            Event::Stopped => break,
            _ => continue,
        }
        io::stdout().flush().unwrap();
    }
    true
}

fn check_ui() {
    use eframe::egui::{self, Event, Pos2, RawInput, Rect, pos2, vec2};
    let context = egui::Context::default();
    crate::widgets::setup(&context);
    let mut app = crate::App::default();
    let render = |app: &mut crate::App, events: Vec<Event>| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(840., 636.))),
            events,
            ..Default::default()
        };
        let _ = context.run(input, |ctx| app.draw(ctx));
    };
    let click = |app: &mut crate::App, pos| {
        render(app, vec![]);
        render(app, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            render(
                app,
                vec![Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
    };
    click(&mut app, pos2(750., 36.));
    assert!(app.provider);
    click(&mut app, pos2(216., 216.));
    render(&mut app, vec![Event::Text("7890,8080".into())]);
    assert_eq!(
        crate::shared_ports(&app.share_ports).unwrap(),
        vec![7890, 8080]
    );
    click(&mut app, pos2(610., 36.));
    assert!(!app.provider);
    click(&mut app, pos2(210., 216.));
    render(&mut app, vec![Event::Paste("PL1.test".into())]);
    assert_eq!(app.code, "PL1.test");
    let (events, rx) = std::sync::mpsc::channel();
    let (tx, mut commands) = tokio::sync::mpsc::unbounded_channel();
    app.session = Some(crate::Session { tx, rx });
    events.send(crate::Event::Ready(vec![7890, 8080])).unwrap();
    app.update_session(&context);
    app.local = "8090".into();
    click(&mut app, pos2(729., 390.));
    assert!(matches!(commands.try_recv(), Ok(Command::Add(8090, 7890))));
    events.send(crate::Event::Added(8090, 7890)).unwrap();
    app.update_session(&context);
    click(&mut app, pos2(757., 461.));
    assert!(matches!(commands.try_recv(), Ok(Command::Remove(8090))));
    click(&mut app, pos2(730., 215.));
    assert!(matches!(commands.try_recv(), Ok(Command::Stop)));
    println!("UI role switch, entry, paste, add, remove and disconnect: PASS");
}
