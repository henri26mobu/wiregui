// App behaviour, without a window. Nothing here may reach pkexec or sudo:
// every toggle below is one that must stop before wg_quick.
use super::*;

const HOOKED: &str = "[Interface]\nPrivateKey = SECRET\nPostUp = id\n";

fn app(test: &str) -> App {
    let dir = std::env::temp_dir().join(format!("wiregui-app-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let (tx, rx) = channel();
    let mut a = App {
        dir,
        tunnels: vec![],
        active: String::new(),
        page: Page::Home,
        loaded: None,
        name: String::new(),
        text: String::new(),
        orig_text: String::new(),
        hide: true,
        stats: String::new(),
        toast: None,
        confirm_delete: false,
        confirm_hooks: None,
        qr: None,
        rx,
        tx,
        ctx: egui::Context::default(),
        tray: None,
        quitting: false,
        busy: false,
        theme: Theme::default(),
        dragon: None,
    };
    write_private(&a.path("vpn"), HOOKED).unwrap();
    a.refresh();
    a
}

fn error(a: &App) -> &str {
    a.toast.as_ref().filter(|t| t.1).map_or("", |t| &t.0)
}

// render two frames (egui needs one to size windows) and return every piece of text drawn
fn screen(a: &mut App) -> String {
    fn texts(s: &egui::Shape, out: &mut String) {
        match s {
            egui::Shape::Text(t) => out.push_str(&format!("{}\n", t.galley.job.text)),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
            _ => {}
        }
    }
    let ctx = a.ctx.clone();
    let mut out = String::new();
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 700.0),
            )),
            ..Default::default()
        };
        let mut full = ctx.run_ui(input, |ui| {
            eframe::App::ui(a, ui, &mut eframe::Frame::_new_kittest())
        });
        out.clear();
        full.shapes.iter().for_each(|c| texts(&c.shape, &mut out));
        full.textures_delta.clear(); // no GPU to upload them to
    }
    out
}

#[test]
fn root_commands_need_a_yes() {
    let mut a = app("hooks");
    a.toggle("vpn".into(), "");
    assert_eq!(a.confirm_hooks, Some(("vpn".into(), "PostUp = id".into())));
    assert!(!a.busy);
    // the file changed since the user accepted: ask again
    a.toggle("vpn".into(), "PostUp = something else");
    assert!(a.confirm_hooks.is_some() && !a.busy);
    let s = screen(&mut a);
    assert!(
        s.contains("Activate anyway") && s.contains("PostUp = id"),
        "{s}"
    );
}

#[test]
fn unreadable_config_is_not_activated() {
    let mut a = app("latin1");
    fs::write(a.path("vpn"), b"# caf\xe9\n[Interface]\nPostUp = id\n").unwrap();
    a.toggle("vpn".into(), "");
    assert!(!a.busy && error(&a).contains("not activating"));
}

#[test]
#[cfg(target_os = "linux")] // macOS names interfaces utunN, stats are not filtered there
fn stats_show_only_the_active_tunnel() {
    let mut a = app("stats");
    a.active = "vpn".into();
    a.stats =
        "interface: wg0\n  endpoint: 192.0.2.9:1\ninterface: vpn\n  endpoint: 192.0.2.1:2".into();
    a.select(Page::Tunnel("vpn".into()));
    let s = screen(&mut a);
    assert!(s.contains("192.0.2.1:2") && !s.contains("192.0.2.9"), "{s}");
}

#[test]
fn no_delete_or_edit_while_toggling_or_active() {
    for (busy, active) in [(true, ""), (false, "vpn")] {
        let mut a = app("locked");
        (a.busy, a.active) = (busy, active.into());
        a.delete("vpn");
        assert_eq!(error(&a), "Stop the tunnel before deleting");
        (a.name, a.text) = ("renamed".into(), "[Interface]".into());
        a.save(Some("vpn".into()));
        assert_eq!(error(&a), "Stop the tunnel before updating");
        assert_eq!(fs::read_to_string(a.path("vpn")).unwrap(), HOOKED);
        assert!(!a.path("renamed").exists());
    }
}

#[test]
fn save_rename_delete() {
    let mut a = app("crud");
    (a.name, a.text) = ("other".into(), "[Interface]".into());
    a.save(Some("vpn".into()));
    assert_eq!(a.tunnels, ["other"]);
    assert_eq!(
        fs::metadata(a.path("other")).unwrap().permissions().mode() & 0o777,
        0o600
    );
    a.save(None);
    assert!(error(&a).contains("already exists"));
    a.name = "../escape".into();
    a.save(None);
    assert!(error(&a).contains("may only contain"));
    a.delete("other");
    assert!(a.tunnels.is_empty());
    assert_eq!(fs::read_dir(&a.dir).unwrap().count(), 0); // no temporary file left behind
}

#[test]
fn errors_stay_until_the_next_action() {
    let mut a = app("toast");
    a.notice("wg-quick exploded", true);
    a.toast.as_mut().unwrap().2 -= Duration::from_secs(60);
    assert!(screen(&mut a).contains("wg-quick exploded"));
    a.select(Page::New);
    assert!(a.toast.is_none());
}

#[test]
fn every_page_renders_and_keys_stay_hidden() {
    let mut a = app("pages");
    for page in [Page::Home, Page::New, Page::Tunnel("vpn".into())] {
        a.select(page);
        assert!(!screen(&mut a).contains("SECRET"));
    }
    a.hide = false;
    assert!(screen(&mut a).contains("SECRET"));
}
