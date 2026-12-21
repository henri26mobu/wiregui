// StatusNotifierItem tray, Linux only. shortcut: no tray on macOS (closing the window quits), use the tray-icon crate if needed.
#[cfg(target_os = "linux")]
mod imp {
    use crate::Msg;
    use eframe::egui;
    use ksni::blocking::TrayMethods;
    use std::sync::mpsc::Sender;

    fn icon(active: bool) -> ksni::Icon {
        let (w, c) = (
            32i32,
            if active {
                [255, 0xFF, 0x6C, 0x0E]
            } else {
                [255, 0x88, 0x88, 0x88]
            },
        );
        let mut data = Vec::new();
        for y in 0..w {
            for x in 0..w {
                let inside = (x - 16) * (x - 16) + (y - 16) * (y - 16) <= 14 * 14;
                data.extend(if inside { c } else { [0; 4] }); // ARGB32
            }
        }
        ksni::Icon {
            width: w,
            height: w,
            data,
        }
    }

    // ---------- tray ----------

    struct Tray {
        tunnels: Vec<String>,
        active: String,
        tx: Sender<Msg>,
        ctx: egui::Context,
    }

    impl Tray {
        fn send(&self, m: Msg) {
            let _ = self.tx.send(m);
            self.ctx.request_repaint();
        }
    }

    impl ksni::Tray for Tray {
        fn id(&self) -> String {
            "wiregui".into()
        }
        fn title(&self) -> String {
            "Wire GUI".into()
        }
        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            vec![icon(!self.active.is_empty())]
        }
        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            use ksni::menu::{MenuItem, StandardItem};
            fn item(label: String, m: impl Fn() -> Msg + Send + 'static) -> MenuItem<Tray> {
                StandardItem {
                    label,
                    activate: Box::new(move |t: &mut Tray| t.send(m())),
                    ..Default::default()
                }
                .into()
            }
            let mut v = vec![
                item("Open Wire GUI".into(), || Msg::Show),
                MenuItem::Separator,
            ];
            for n in &self.tunnels {
                let label = if *n == self.active {
                    format!("{n} (active)")
                } else {
                    n.clone()
                };
                let n = n.clone();
                v.push(item(label, move || Msg::Toggle(n.clone())));
            }
            v.push(MenuItem::Separator);
            v.push(item("Quit".into(), || Msg::Quit));
            v
        }
    }

    pub struct Handle(ksni::blocking::Handle<Tray>);

    impl Handle {
        pub fn sync(&self, t: Vec<String>, a: String) {
            self.0.update(move |tr| {
                tr.tunnels = t;
                tr.active = a;
            });
        }
    }

    pub fn spawn(tx: Sender<Msg>, ctx: egui::Context) -> Option<Handle> {
        Tray {
            tunnels: vec![],
            active: String::new(),
            tx,
            ctx,
        }
        .spawn()
        .ok()
        .map(Handle)
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use crate::Msg;
    use eframe::egui;
    use std::sync::mpsc::Sender;

    pub struct Handle;

    impl Handle {
        pub fn sync(&self, _: Vec<String>, _: String) {}
    }

    pub fn spawn(_: Sender<Msg>, _: egui::Context) -> Option<Handle> {
        None
    }
}

pub use imp::{Handle, spawn};
