<p align="center"><img width="300" src="https://i.imgur.com/9UGXWYE.png" alt="WireGUI logo"></p>
<h1 align="center">WireGUI</h1>
<p align="center">A native <a href="https://www.wireguard.com/">WireGuard</a> interface written in Rust, for Linux and macOS</p>
<p align="center">
  <img src="https://img.shields.io/badge/Rust-egui-000000?style=flat-square&logo=rust" alt="Rust">
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS-lightgrey?style=flat-square" alt="Platform">
  <a href="LICENSE.md"><img src="https://img.shields.io/badge/license-MIT-green?style=flat-square" alt="License"></a>
</p>
<p align="center"><a href="README-FR.md">🇫🇷 Version française</a></p>

Fork of [Devsfy/wiregui](https://github.com/Devsfy/wiregui). Version 2.0.0 is a full rewrite in Rust: no more Electron or Node.

## Features

- Activate and deactivate tunnels, from the window or the tray icon (Linux)
- Create, edit, import and delete tunnels
- Private keys hidden by default
- Export as `.conf`, or as a QR code for a phone
- Live stats of the active tunnel (optional, see below)

Tunnels are stored in `~/.config/wiregui/configurations`, as before. The Releases page has `.deb`, `.rpm` and AppImage packages for Linux and `.dmg` images for macOS (untested). Releases up to 1.8.6 are the old Electron app.

## Arch Linux

```bash
git clone https://github.com/henri26mobu/wiregui.git
cd wiregui
```

### Build and install
```bash
sudo pacman -S --needed rust wireguard-tools polkit
cargo build --release
sudo install -Dm755 target/release/wiregui-rs /usr/local/bin/wiregui
sudo install -Dm644 polkit/org.wiregui.toggle.policy /usr/share/polkit-1/actions/org.wiregui.toggle.policy
```
The polkit policy lets `pkexec wg-quick` ask for your password through the graphical prompt (without it, activating a tunnel fails).

### Tray icon
On Wayland a window cannot be hidden, so closing it quits the app (active tunnels stay up).
The tray uses StatusNotifierItem (works with waybar's `tray` module, KDE, GNOME with the AppIndicator extension). Without a tray host, closing the window quits the app.

### Live stats (optional)
`wg show` needs privileges. This lets your user, and only your user, run exactly `wg show` as root (private keys stay hidden):
```bash
echo "$USER ALL=(root) NOPASSWD: /usr/bin/wg show" | sudo tee /etc/sudoers.d/wiregui && sudo chmod 0440 /etc/sudoers.d/wiregui
```
Do not use `setcap cap_net_admin` on `wg`: every local user could then reconfigure your tunnels. If you set it before, remove it with `sudo setcap -r /usr/bin/wg`.

The active tunnel is detected without privileges, only the live stats need this.

### Tunnel won't activate / DNS broken (`resolvconf: signature mismatch`)
When the `.conf` has a `DNS =` line, `wg-quick` calls `resolvconf`. Check what manages DNS:
```bash
readlink -f /etc/resolv.conf
```

**systemd-resolved** (`/run/systemd/resolve/stub-resolv.conf`): use systemd's `resolvconf`. `openresolv` is incompatible and causes `signature mismatch`.
```bash
sudo pacman -Rdd openresolv              # only if installed
sudo pacman -S systemd-resolvconf
```
Check with the tunnel up: `resolvectl dns` lists the `.conf` DNS on the tunnel interface.

**NetworkManager without systemd-resolved** (`/etc/resolv.conf` is a regular file): use `openresolv`.
```bash
sudo pacman -S openresolv
sudo tee /etc/NetworkManager/conf.d/rc-manager.conf << 'END'
[main]
rc-manager=resolvconf
END
sudo ln -sf /run/resolvconf/resolv.conf /etc/resolv.conf
sudo resolvconf -u
sudo systemctl restart NetworkManager
```

## macOS (untested)
```bash
brew install wireguard-tools bash   # wg-quick needs bash >= 4
cargo build --release
```
Activating a tunnel shows the standard administrator password prompt (osascript). No tray icon yet: closing the window quits the app. Live stats need `echo "$USER ALL=(root) NOPASSWD: /opt/homebrew/bin/wg show" | sudo tee /etc/sudoers.d/wiregui` (use `/usr/local/bin/wg` on Intel).

## Upgrading from 1.x
The Electron app could write `/etc/sudoers.d/wiregui` allowing **every user** to run `wg` as root. If `sudo cat /etc/sudoers.d/wiregui` shows `ALL ALL=`, replace it with the per-user line above.

## License

[MIT](LICENSE.md)
