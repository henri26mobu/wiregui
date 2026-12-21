// WireGUI in Rust: same config dir and polkit rule as the Electron version.
// Unix only: Linux (pkexec, ksni tray) and macOS (osascript, no tray yet).
use eframe::egui::{self, Color32, RichText};
mod icons;
#[cfg(test)]
mod tests_app;
mod theme;
mod tray;
use icons::Icon;
use std::{
    fs,
    io::Write,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::{Duration, Instant},
};
use theme::Theme;

enum Msg {
    Active(String),
    Stats(String),
    Toggle(String),
    Toggled(Result<String, String>),
    Notice(String, bool),
    Imported(String, String),
    Show,
    Quit,
}

// ---------- system helpers ----------

fn sh(cmd: &str, args: &[&str]) -> Result<String, String> {
    let o = Command::new(cmd)
        .args(args)
        .output()
        .map_err(|e| format!("{cmd}: {e}"))?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into())
    } else {
        Err(String::from_utf8_lossy(&o.stderr).trim().into())
    }
}

// only tunnels this app manages: another WireGuard interface on the machine is none of its business
fn ours(dir: &Path, names: impl Iterator<Item = String>) -> String {
    names
        .into_iter()
        .find(|n| dir.join(format!("{n}.conf")).exists())
        .unwrap_or_default()
}

// Linux: listing wireguard links needs no privileges (wg show needs CAP_NET_ADMIN).
#[cfg(target_os = "linux")]
fn active_tunnel(dir: &Path) -> String {
    let links = sh("ip", &["-br", "link", "show", "type", "wireguard"]).unwrap_or_default();
    ours(
        dir,
        links
            .lines()
            .filter_map(|l| Some(l.split_whitespace().next()?.split('@').next()?.to_string())),
    )
}

// macOS: wg-quick leaves /var/run/wireguard/<name>.name while a tunnel is up.
#[cfg(target_os = "macos")]
fn active_tunnel(dir: &Path) -> String {
    let files = fs::read_dir("/var/run/wireguard")
        .into_iter()
        .flatten()
        .flatten();
    ours(
        dir,
        files.filter_map(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_suffix(".name")
                .map(String::from)
        }),
    )
}

#[cfg(target_os = "linux")]
fn wg_quick(up: bool, path: &str) -> Result<String, String> {
    sh(
        "pkexec",
        &["wg-quick", if up { "up" } else { "down" }, path],
    )
}

#[cfg(target_os = "macos")]
fn wg_quick(up: bool, path: &str) -> Result<String, String> {
    let q = path.replace('\'', "'\\''");
    let cmd = format!(
        "PATH=/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin wg-quick {} '{q}'",
        if up { "up" } else { "down" }
    );
    let script = format!(
        "do shell script \"{}\" with administrator privileges",
        cmd.replace('\\', "\\\\").replace('"', "\\\"")
    );
    sh("osascript", &["-e", &script])
}

// shortcut: after one refusal sudo is not retried (each one is logged); a new sudoers rule needs an app restart.
fn wg_show(name: &str, sudo: &mut bool) -> String {
    sh("wg", &["show"])
        .or_else(|e| {
            if *sudo {
                sh("sudo", &["-n", "wg", "show"]).inspect_err(|_| *sudo = false)
            } else {
                Err(e)
            }
        })
        .unwrap_or_else(|_| sysfs_transfer(name))
}

// Linux, no privileges: rx/tx counters only (endpoint/handshake need wg show). shortcut: no sysfs on macOS, falls back to "unavailable".
fn sysfs_transfer(name: &str) -> String {
    let rd = |f: &str| {
        fs::read_to_string(format!("/sys/class/net/{name}/statistics/{f}"))
            .ok()
            .and_then(|s| s.trim().parse::<f64>().ok())
    };
    let fmt = |mut b: f64| {
        let u = ["B", "KiB", "MiB", "GiB", "TiB"];
        let mut i = 0;
        while b >= 1024.0 && i < 4 {
            b /= 1024.0;
            i += 1;
        }
        format!("{b:.2} {}", u[i])
    };
    match (rd("rx_bytes"), rd("tx_bytes")) {
        (Some(r), Some(t)) => format!("transfer: {} received, {} sent", fmt(r), fmt(t)),
        _ => "Stats unavailable".into(),
    }
}

fn valid_name(name: &str) -> Result<(), String> {
    // same rule as wg-quick; also blocks path traversal since name becomes a filename
    let ok = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "_=+.-".contains(c));
    match name.len() {
        0 => Err("Name cannot be empty".into()),
        16.. => Err("Filename is too long, maximum 15 characters".into()),
        _ if !ok => Err("Name may only contain letters, digits and _=+.-".into()),
        _ => Ok(()),
    }
}

// lowercased key and raw key of a "Key = value" line
fn key(line: &str) -> (String, &str) {
    let raw = line.split('=').next().unwrap_or("").trim();
    (raw.to_ascii_lowercase(), raw)
}

fn mask_secrets(text: &str) -> String {
    let mask = |l: &str| match key(l) {
        (k, raw) if l.contains('=') && (k == "privatekey" || k == "presharedkey") => {
            format!("{raw} = ****************************")
        }
        _ => l.to_string(),
    };
    text.lines().map(mask).collect::<Vec<_>>().join("\n")
}

// wg-quick runs these lines as root
fn hooks(text: &str) -> String {
    // read the key the way wg-quick does: bash drops NUL bytes, and everything from '#' on
    let root = |l: &&str| {
        let clean = l.replace('\0', "");
        matches!(
            key(clean.split('#').next().unwrap_or("")).0.as_str(),
            "preup" | "postup" | "predown" | "postdown"
        )
    };
    text.lines().filter(root).collect::<Vec<_>>().join("\n")
}

// owner-only, and atomic: a crash or a full disk leaves the previous file intact
fn write_private(p: &Path, text: &str) -> std::io::Result<()> {
    let mut tmp = p.as_os_str().to_owned();
    tmp.push(".wiregui-tmp");
    let tmp = PathBuf::from(tmp);
    let _ = fs::remove_file(&tmp); // a leftover or a planted link: create_new never follows it
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let done = f
        .set_permissions(fs::Permissions::from_mode(0o600))
        .and_then(|_| f.write_all(text.as_bytes()))
        .and_then(|_| f.sync_all())
        .and_then(|_| fs::rename(&tmp, p));
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

fn conf_dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("WireGuard Config", &["conf"])
}

// ---------- app ----------

#[derive(PartialEq, Clone)]
enum Page {
    Home,
    New,
    Tunnel(String),
}

struct App {
    dir: PathBuf,
    tunnels: Vec<String>,
    active: String,
    page: Page,
    loaded: Option<Page>, // page whose data is in the edit fields
    name: String,
    text: String,
    orig_text: String,
    hide: bool,
    stats: String,
    toast: Option<(String, bool, Instant)>,
    confirm_delete: bool,
    confirm_hooks: Option<(String, String)>, // tunnel and its root commands, waiting for a yes
    qr: Option<qrcode::QrCode>,
    rx: Receiver<Msg>,
    tx: Sender<Msg>,
    ctx: egui::Context,
    tray: Option<tray::Handle>,
    quitting: bool,
    busy: bool,
    theme: Theme,
    dragon: Option<egui::TextureHandle>,
}

impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        let dir = dirs::config_dir().unwrap().join("wiregui/configurations");
        let _ = fs::create_dir_all(&dir);
        let (tx, rx) = channel();
        let ctx = cc.egui_ctx.clone();

        let theme =
            Theme::parse(&fs::read_to_string(dir.with_file_name("theme")).unwrap_or_default());
        theme.apply(&ctx);
        let dragon = theme::dragon(&ctx);

        // background poller: active tunnel + stats every 2s
        let (ptx, pctx, pdir) = (tx.clone(), ctx.clone(), dir.clone());
        let mut sudo = true;
        thread::spawn(move || {
            loop {
                let a = active_tunnel(&pdir);
                let stats = if a.is_empty() {
                    None
                } else {
                    Some(wg_show(&a, &mut sudo))
                };
                let _ = ptx.send(Msg::Active(a));
                if let Some(s) = stats {
                    let _ = ptx.send(Msg::Stats(s));
                }
                pctx.request_repaint();
                thread::sleep(Duration::from_secs(2));
            }
        });

        let tray = tray::spawn(tx.clone(), ctx.clone());
        let mut app = App {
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
            ctx,
            tray,
            quitting: false,
            busy: false,
            theme,
            dragon,
        };
        app.refresh();
        if sh("wg", &["--version"]).is_err() {
            app.notice("Wireguard is not installed on the system.", true);
        }
        app
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.conf"))
    }

    fn notice(&mut self, m: impl Into<String>, err: bool) {
        self.toast = Some((m.into(), err, Instant::now()));
    }

    fn refresh(&mut self) {
        let mut v: Vec<String> = fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                e.path()
                    .file_stem()
                    .filter(|_| e.path().extension().is_some_and(|x| x == "conf"))
                    .map(|s| s.to_string_lossy().into())
            })
            .collect();
        v.sort();
        self.tunnels = v;
        self.sync_tray();
    }

    fn sync_tray(&self) {
        if let Some(h) = &self.tray {
            h.sync(self.tunnels.clone(), self.active.clone());
        }
    }

    fn check(&self, name: &str, text: &str, own: Option<&str>) -> Result<(), String> {
        valid_name(name)?;
        if text.trim().is_empty() {
            return Err("Interface cannot be empty".into());
        }
        if Some(name) != own && self.tunnels.iter().any(|t| t == name) {
            return Err(format!("A tunnel named {name} already exists"));
        }
        Ok(())
    }

    // up, or about to be
    fn locked(&self, name: &str) -> bool {
        self.busy || self.active == name
    }

    // run a job off the UI thread and feed its message back
    fn spawn(&self, f: impl FnOnce() -> Option<Msg> + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        thread::spawn(move || {
            if let Some(m) = f() {
                let _ = tx.send(m);
                ctx.request_repaint();
            }
        });
    }

    // `approved` is the root commands the user has just accepted ("" for none)
    fn toggle(&mut self, name: String, approved: &str) {
        if self.busy {
            return;
        }
        if !self.active.is_empty() && self.active != name {
            return self.notice(
                "Another tunnel is already running, deactivate it first.",
                true,
            );
        }
        let (up, path) = (self.active != name, self.path(&name));
        let root = match up.then(|| fs::read_to_string(&path)) {
            Some(Ok(text)) => hooks(&text),
            Some(Err(e)) => {
                return self.notice(
                    format!("Cannot check {name} for root commands, not activating: {e}"),
                    true,
                );
            }
            None => String::new(),
        };
        if !root.is_empty() && root != approved {
            self.ctx
                .send_viewport_cmd(egui::ViewportCommand::Visible(true));
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            self.confirm_hooks = Some((name, root));
            return;
        }
        self.busy = true;
        self.toast = None;
        self.spawn(move || {
            let r = wg_quick(up, &path.to_string_lossy());
            Some(Msg::Toggled(
                r.map(|_| if up { name } else { String::new() })
                    .map_err(|e| {
                        if e.is_empty() {
                            "Authentication cancelled or failed".into()
                        } else {
                            e
                        }
                    }),
            ))
        });
    }

    fn set_theme(&mut self, t: Theme) {
        self.theme = t;
        t.apply(&self.ctx);
        if let Err(e) = fs::write(self.dir.with_file_name("theme"), t.serialize()) {
            self.notice(format!("Could not save theme: {e}"), true);
        }
    }

    fn select(&mut self, p: Page) {
        self.page = p;
        self.confirm_delete = false;
        self.toast = None;
    }

    fn load_page(&mut self) {
        if self.loaded.as_ref() == Some(&self.page) {
            return;
        }
        self.loaded = Some(self.page.clone());
        self.hide = true;
        match self.page.clone() {
            Page::Tunnel(n) => {
                self.text = fs::read_to_string(self.path(&n)).unwrap_or_default();
                self.name = n;
                self.orig_text = self.text.clone();
            }
            _ => {
                self.name.clear();
                self.text.clear();
            }
        }
    }

    fn handle(&mut self, m: Msg, ctx: &egui::Context) {
        match m {
            Msg::Active(a) => {
                if a != self.active {
                    self.active = a;
                    self.sync_tray();
                }
            }
            Msg::Stats(s) => self.stats = s,
            Msg::Toggle(n) => self.toggle(n, ""),
            Msg::Toggled(r) => {
                self.busy = false;
                match r {
                    Ok(a) => {
                        let msg = if a.is_empty() {
                            format!("Deactivated {}", self.active)
                        } else {
                            format!("Activated {a}")
                        };
                        self.active = a;
                        self.sync_tray();
                        self.notice(msg, false);
                    }
                    Err(e) => self.notice(e, true),
                }
            }
            Msg::Notice(m, e) => self.notice(m, e),
            Msg::Imported(n, t) => {
                if !hooks(&t).is_empty() {
                    self.notice("Warning: this config runs commands as root (PreUp/PostUp/PreDown/PostDown). Check them before activating.", true);
                }
                self.page = Page::New;
                self.loaded = Some(Page::New);
                self.name = n;
                self.text = t;
            }
            Msg::Show => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            Msg::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn import(&self) {
        self.spawn(|| {
            let f = conf_dialog().pick_file()?;
            Some(match fs::read_to_string(&f) {
                Ok(t) => Msg::Imported(
                    f.file_stem().unwrap_or_default().to_string_lossy().into(),
                    t,
                ),
                Err(e) => Msg::Notice(format!("Could not read file: {e}"), true),
            })
        });
    }

    fn export(&self) {
        let (name, text) = (self.name.clone(), self.text.clone());
        self.spawn(move || {
            let f = conf_dialog()
                .set_file_name(format!("{name}.conf"))
                .save_file()?;
            Some(match write_private(&f, &text) {
                Ok(_) => Msg::Notice(format!("Exported to {}", f.display()), false),
                Err(e) => Msg::Notice(format!("Export failed: {e}"), true),
            })
        });
    }

    // ---------- pages ----------

    fn home(&self, ui: &mut egui::Ui) {
        let p = self.theme.palette();
        let side = (ui.available_width().min(ui.available_height()) * 0.4).min(300.0);
        ui.add_space((ui.available_height() - side - 90.0).max(0.0) / 2.0);
        ui.vertical_centered(|ui| {
            if let Some(d) = &self.dragon {
                let tint =
                    Color32::WHITE.gamma_multiply(if self.theme.classic { 0.5 } else { 0.25 });
                ui.add(egui::Image::new((d.id(), egui::vec2(side, side))).tint(tint));
            }
            ui.add_space(32.0);
            ui.label(RichText::new("Click \"New Tunnel\" to add a new tunnel").color(p.weak));
            ui.add_space(12.0);
            ui.label(RichText::new("Click an existing tunnel to open it").color(p.weak));
        });
    }

    fn form(&mut self, ui: &mut egui::Ui, existing: Option<String>) {
        let is_new = existing.is_none();
        ui.horizontal(|ui| {
            ui.heading(existing.as_deref().unwrap_or("New Tunnel"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if is_new {
                    if ui.button("Import").clicked() {
                        self.import();
                    }
                } else {
                    if self
                        .icon_button(ui, Icon::Trash, self.theme.palette().red, "Delete")
                        .clicked()
                    {
                        self.confirm_delete = true;
                    }
                    if self
                        .icon_button(ui, Icon::Qr, self.theme.palette().text, "QR code")
                        .clicked()
                    {
                        self.show_qr(existing.as_deref().unwrap());
                    }
                    let (eye, hint) = if self.hide {
                        (Icon::Eye, "Show secrets")
                    } else {
                        (Icon::EyeOff, "Hide secrets")
                    };
                    if self
                        .icon_button(ui, eye, self.theme.palette().text, hint)
                        .clicked()
                    {
                        self.hide = !self.hide;
                    }
                    if self
                        .icon_button(
                            ui,
                            Icon::Download,
                            self.theme.palette().text,
                            "Export .conf",
                        )
                        .clicked()
                    {
                        self.export();
                    }
                }
            });
        });
        if self.confirm_delete {
            ui.horizontal(|ui| {
                ui.colored_label(
                    self.theme.palette().red,
                    "Delete this tunnel? This cannot be undone.",
                );
                if ui.button("Delete").clicked() {
                    self.delete(existing.as_deref().unwrap());
                }
                if ui.button("Keep").clicked() {
                    self.confirm_delete = false;
                }
            });
        }
        ui.horizontal(|ui| {
            ui.label("Name:");
            ui.text_edit_singleline(&mut self.name);
        });
        ui.horizontal(|ui| {
            ui.label("Interface:");
            if !is_new && self.hide {
                ui.weak("Keys are hidden");
            }
        });
        let h = (ui.available_height() - 180.0).max(120.0);
        egui::ScrollArea::vertical().max_height(h).show(ui, |ui| {
            let w = ui.available_width();
            let hidden = !is_new && self.hide;
            let mut masked = if hidden {
                mask_secrets(&self.text)
            } else {
                String::new()
            };
            let text = if hidden { &mut masked } else { &mut self.text };
            ui.add_sized(
                [w, h],
                egui::TextEdit::multiline(text)
                    .font(egui::TextStyle::Monospace)
                    .interactive(!hidden),
            );
        });
        if existing.as_ref() == Some(&self.active) {
            self.stats_box(ui);
        }
        ui.add_space(8.0);
        let p = self.theme.palette();
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let dirty = self.name != existing.clone().unwrap_or_default()
                    || self.text != self.orig_text;
                if ui
                    .add_enabled(
                        is_new && !self.name.is_empty() && !self.text.is_empty()
                            || !is_new && dirty,
                        self.filled("Save", p.green, p.green.gamma_multiply(0.16)),
                    )
                    .clicked()
                {
                    self.save(existing.clone());
                }
                if let Some(n) = &existing {
                    let label = if *n == self.active {
                        "Deactivate"
                    } else {
                        "Activate"
                    };
                    if ui
                        .add_enabled(!self.busy, self.filled(label, p.ink_text, p.ink))
                        .clicked()
                    {
                        self.toggle(n.clone(), "");
                    }
                }
                if ui.button("Cancel").clicked() {
                    self.select(Page::Home);
                }
            });
        });
    }

    // square button holding a drawn icon (the emoji font renders poorly)
    fn icon_button(
        &self,
        ui: &mut egui::Ui,
        icon: Icon,
        color: Color32,
        hint: &str,
    ) -> egui::Response {
        let r = ui
            .add(
                egui::Button::new("")
                    .min_size(egui::vec2(30.0, 30.0))
                    .corner_radius(self.pill()),
            )
            .on_hover_text(hint);
        icons::paint(ui.painter(), r.rect.center(), icon, color);
        r
    }

    fn filled(&self, label: &str, text: Color32, fill: Color32) -> egui::Button<'static> {
        egui::Button::new(RichText::new(label).color(text))
            .fill(fill)
            .corner_radius(self.pill())
    }

    fn pill(&self) -> u8 {
        if self.theme.classic { 4 } else { 255 }
    }

    fn stats_box(&self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.label(RichText::new("LIVE STATS").small().strong());
            let mut ours = true;
            for l in self.stats.lines().map(str::trim) {
                if let Some(i) = l.strip_prefix("interface: ") {
                    ours = cfg!(target_os = "macos") || i == self.active;
                }
                if ours
                    && [
                        "endpoint:",
                        "allowed ips:",
                        "latest handshake:",
                        "transfer:",
                        "Stats unavailable",
                    ]
                    .iter()
                    .any(|k| l.starts_with(k))
                {
                    ui.label(RichText::new(l).monospace().small());
                }
            }
        });
    }

    fn show_qr(&mut self, name: &str) {
        let content = fs::read_to_string(self.path(name)).unwrap_or_default();
        if !content.contains("[Interface]") || !content.contains("PrivateKey") {
            return self.notice("Invalid config", true);
        }
        match qrcode::QrCode::with_error_correction_level(content, qrcode::EcLevel::M) {
            Ok(q) => self.qr = Some(q),
            Err(_) => self.notice("Failed to generate QR code (config too large)", true),
        }
    }

    fn save(&mut self, existing: Option<String>) {
        let own = existing.as_deref();
        if let Err(e) = self.check(&self.name, &self.text, own) {
            return self.notice(e, true);
        }
        if own.is_some_and(|o| self.locked(o)) {
            return self.notice("Stop the tunnel before updating", true);
        }
        if let Err(e) = write_private(&self.path(&self.name), &self.text) {
            return self.notice(e.to_string(), true);
        }
        if let Some(o) = own.filter(|o| {
            *o != self.name && !(cfg!(target_os = "macos") && o.eq_ignore_ascii_case(&self.name))
        }) {
            let _ = fs::remove_file(self.path(o));
        }
        let n = self.name.clone();
        self.refresh();
        self.loaded = None;
        self.select(Page::Tunnel(n));
        self.notice("Saved", false);
    }

    fn delete(&mut self, name: &str) {
        if self.locked(name) {
            self.confirm_delete = false;
            return self.notice("Stop the tunnel before deleting", true);
        }
        match fs::remove_file(self.path(name)) {
            Ok(_) => {
                self.refresh();
                self.select(Page::Home);
            }
            Err(e) => self.notice(e.to_string(), true),
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        while let Ok(m) = self.rx.try_recv() {
            self.handle(m, &ctx);
        }
        // close button hides to tray, unless there is no tray or we are quitting.
        // shortcut: Wayland cannot hide a window, so closing quits there; keeping the tray needs the window to be recreated.
        let can_hide =
            self.tray.is_some() && std::env::var_os("WAYLAND_DISPLAY").is_none_or(|v| v.is_empty());
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting && can_hide {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        self.load_page();

        let p = self.theme.palette();
        theme::background(ui.painter(), ui.max_rect(), &p);
        let glass = egui::Frame::new().fill(p.panel).stroke((1.0, p.line));
        let side = if self.theme.classic {
            glass.inner_margin(12)
        } else {
            glass.inner_margin(14).outer_margin(12).corner_radius(22)
        };

        egui::Panel::left("side")
            .exact_size(if self.theme.classic { 250.0 } else { 270.0 })
            .resizable(false)
            .show_separator_line(false)
            .frame(side)
            .show(ui, |ui| {
                let new = self.filled("New Tunnel", p.ink_text, p.ink);
                let r = ui.add_sized([ui.available_width(), 32.0], new);
                icons::paint(
                    ui.painter(),
                    egui::pos2(r.rect.left() + 20.0, r.rect.center().y),
                    Icon::Plus,
                    p.ink_text,
                );
                if r.clicked() {
                    self.select(Page::New);
                }
                ui.add_space(20.0);
                ui.label(RichText::new("TUNNELS").small().strong().color(p.weak));
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .max_height((ui.available_height() - 36.0).max(0.0))
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        for n in self.tunnels.clone() {
                            let dot = if n == self.active {
                                p.green
                            } else {
                                p.weak.gamma_multiply(0.6)
                            };
                            let selected = self.page == Page::Tunnel(n.clone());
                            let row = egui::Button::new(("     ", RichText::new(&n).color(p.text)))
                                .fill(if selected {
                                    p.hover
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .min_size(egui::vec2(ui.available_width(), 40.0))
                                .right_text("");
                            let r = ui.add(row);
                            ui.painter().circle_filled(
                                r.rect.left_center() + egui::vec2(14.0, 0.0),
                                4.0,
                                dot,
                            );
                            if r.clicked() {
                                self.select(Page::Tunnel(n));
                            }
                        }
                    });
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                                .small()
                                .color(p.weak),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mut t = self.theme;
                            if self
                                .icon_button(
                                    ui,
                                    Icon::Layers,
                                    p.text,
                                    if t.classic {
                                        "Thème verre"
                                    } else {
                                        "Thème classique"
                                    },
                                )
                                .clicked()
                            {
                                t.classic = !t.classic;
                            }
                            let (mode, hint) = if t.light {
                                (Icon::Moon, "Mode sombre")
                            } else {
                                (Icon::Sun, "Mode clair")
                            };
                            if self.icon_button(ui, mode, p.text, hint).clicked() {
                                t.light = !t.light;
                            }
                            if t != self.theme {
                                self.set_theme(t);
                            }
                        });
                    });
                });
            });

        let bare = egui::Frame::new().inner_margin(12);
        egui::Panel::bottom("toast")
            .show_separator_line(false)
            .frame(bare)
            .show(ui, |ui| {
                // errors stay until the next action, the rest fades after 5 s
                if let Some((m, err, _)) = self
                    .toast
                    .as_ref()
                    .filter(|(_, err, t)| *err || t.elapsed() < Duration::from_secs(5))
                {
                    ui.colored_label(if *err { p.red } else { p.text }, m);
                    if !*err {
                        ctx.request_repaint_after(Duration::from_secs(1));
                    }
                }
            });

        egui::CentralPanel::default().frame(bare).show(ui, |ui| {
            let existing = match self.page.clone() {
                Page::Home => return self.home(ui),
                Page::New => None,
                Page::Tunnel(n) => Some(n),
            };
            // centred 575px card
            let mut r = ui
                .available_rect_before_wrap()
                .shrink2(egui::vec2(0.0, 24.0));
            r = egui::Rect::from_center_size(
                r.center(),
                egui::vec2(r.width().min(575.0), r.height()),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                glass
                    .inner_margin(24)
                    .corner_radius(if self.theme.classic { 4 } else { 22 })
                    .show(ui, |ui| self.form(ui, existing));
            });
        });

        if let Some((name, root)) = self.confirm_hooks.clone() {
            egui::Window::new("Run commands as administrator?")
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(&ctx, |ui| {
                    ui.label(format!("Activating {name} will run:"));
                    egui::ScrollArea::vertical()
                        .max_height(300.0)
                        .show(ui, |ui| ui.monospace(&root));
                    ui.horizontal(|ui| {
                        if ui.button("Activate anyway").clicked() {
                            self.confirm_hooks = None;
                            self.toggle(name, &root);
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirm_hooks = None;
                        }
                    });
                });
        }

        let mut open = self.qr.is_some();
        if let Some(q) = &self.qr {
            egui::Window::new("QR Code")
                .open(&mut open)
                .collapsible(false)
                .show(&ctx, |ui| {
                    let (w, cell) = (q.width(), 6.0);
                    let (r, _) = ui.allocate_exact_size(
                        egui::vec2((w + 4) as f32 * cell, (w + 4) as f32 * cell),
                        egui::Sense::hover(),
                    );
                    ui.painter().rect_filled(r, 0.0, Color32::WHITE);
                    for (i, c) in q.to_colors().iter().enumerate() {
                        if *c == qrcode::Color::Dark {
                            let p = r.min
                                + egui::vec2(((i % w) + 2) as f32, ((i / w) + 2) as f32) * cell;
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(p, egui::vec2(cell, cell)),
                                0.0,
                                Color32::BLACK,
                            );
                        }
                    }
                });
        }
        if !open {
            self.qr = None;
        }
    }
}

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 700.0])
            .with_min_inner_size([700.0, 500.0])
            .with_app_id("wiregui"),
        ..Default::default()
    };
    // Homebrew is not in a GUI app's PATH on macOS
    #[cfg(target_os = "macos")]
    unsafe {
        std::env::set_var(
            "PATH",
            format!(
                "/usr/local/bin:/opt/homebrew/bin:{}",
                std::env::var("PATH").unwrap_or_default()
            ),
        )
    };
    eframe::run_native("Wire GUI", opts, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(valid_name("omarchy_vpn").is_ok());
        assert!(valid_name("").is_err());
        assert!(valid_name("../etc/x").is_err());
        assert!(valid_name("0123456789abcdef").is_err());
    }

    #[test]
    fn root_commands() {
        assert_eq!(hooks("[Interface]\n postUP = id"), " postUP = id");
        for sneaky in ["PostUp # = id", "PostUp#x=id", "Post\0Up = id"] {
            assert_eq!(hooks(sneaky), sneaky);
        }
        assert!(hooks("[Interface]\n# PostUp = id\nAddress = 10.0.0.2/32").is_empty());
    }

    #[test]
    fn private_files() {
        let p = std::env::temp_dir().join(format!("wiregui-test-{}", std::process::id()));
        fs::write(&p, "old and longer").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o644)).unwrap();
        write_private(&p, "new").unwrap();
        assert_eq!(
            fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(fs::read_to_string(&p).unwrap(), "new");
        // a write that cannot complete must not touch the previous content
        let tmp = PathBuf::from(format!("{}.wiregui-tmp", p.display()));
        fs::create_dir(&tmp).unwrap();
        assert!(write_private(&p, "lost").is_err());
        assert_eq!(fs::read_to_string(&p).unwrap(), "new");
        fs::remove_dir(tmp).unwrap();
        fs::remove_file(p).unwrap();
    }

    #[test]
    fn only_our_tunnels_are_active() {
        let d = std::env::temp_dir().join(format!("wiregui-ours-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("mine.conf"), "").unwrap();
        assert_eq!(
            ours(&d, ["other", "mine"].map(String::from).into_iter()),
            "mine"
        );
        assert_eq!(ours(&d, ["other"].map(String::from).into_iter()), "");
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn masks() {
        let m = mask_secrets("[Interface]\nPrivateKey = abc=\nAddress = 10.0.0.2/32");
        assert!(!m.contains("abc") && m.contains("Address = 10.0.0.2/32"));
    }
}
