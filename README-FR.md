<h1 align="center">WireGUI</h1>
<p align="center">Une interface <a href="https://www.wireguard.com/">WireGuard</a> native écrite en Rust, pour Linux et macOS</p>
<p align="center"><a href="README.md">🇬🇧 English version</a></p>

Fork de [Devsfy/wiregui](https://github.com/Devsfy/wiregui). La version 2.0.0 est entièrement réécrite en Rust : plus d'Electron ni de Node.

## Fonctions

- Activer et désactiver un tunnel, depuis la fenêtre ou l'icône de la barre (Linux)
- Créer, modifier, importer et supprimer des tunnels
- Clés privées masquées par défaut
- Export en `.conf`, ou en QR code pour un téléphone
- Statistiques en direct du tunnel actif (facultatif)

Les tunnels restent dans `~/.config/wiregui/configurations`. La page Releases propose des paquets `.deb`, `.rpm` et AppImage pour Linux et des images `.dmg` pour macOS (non testées). Les releases jusqu'à la 1.8.6 sont l'ancienne appli Electron.

## Installation (Arch Linux)

```bash
sudo pacman -S --needed rust wireguard-tools polkit
git clone https://github.com/henri26mobu/wiregui.git
cd wiregui
cargo build --release
sudo install -Dm755 target/release/wiregui-rs /usr/local/bin/wiregui
sudo install -Dm644 polkit/org.wiregui.toggle.policy /usr/share/polkit-1/actions/org.wiregui.toggle.policy
```

Statistiques en direct : voir la [version anglaise](README.md#live-stats-optional). Dépannage DNS et macOS (non testé) : aussi dans la version anglaise.

## Venant de la 1.x

L'appli Electron pouvait écrire `/etc/sudoers.d/wiregui` en autorisant **tous les utilisateurs** à lancer `wg` en administrateur. Si `sudo cat /etc/sudoers.d/wiregui` affiche `ALL ALL=`, remplace la ligne par celle du README anglais, limitée à ton compte.

## Licence

[MIT](LICENSE.md)
