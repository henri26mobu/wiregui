# WireGUI

A native Rust (egui) interface for [WireGuard](https://www.wireguard.com/), for Linux and macOS (no Windows).

Fork of [Devsfy/wiregui](https://github.com/Devsfy/wiregui). Since 2.0.0 it no longer uses Electron; tunnels stay in `~/.config/wiregui/configurations`.

## Arch Linux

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

## License

[MIT](LICENSE.md)
