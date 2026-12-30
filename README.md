# GPO Autofish for Linux

A fishing macro for Grand Piece Online (Roblox) that runs natively on Linux. It casts, plays the reel minigame, and casts again. It can also buy bait, store devil fruits and send Discord alerts.

This is a Linux port of [arielldev/gpo-fishing](https://github.com/arielldev/gpo-fishing) v4.0.1. If you use Windows, get the original instead.

> **Use at your own risk.** Check the current Roblox and GPO rules on macros before using this. Your account is your responsibility.

## Will it work on my computer?

You need all of these:

- **KDE Plasma 6 on Wayland.** GNOME, Hyprland and X11 sessions are not supported.
- **Roblox running through [Sober](https://sober.vinegarhq.org).**
- **Display scale at 100%** (System Settings › Display).
- **A QWERTY keyboard layout.**

It has only been tested on CachyOS (Arch-based). Other distros with Plasma 6 may work, but the package names will differ.

## Install

There is no ready-made download: a script builds the app on your computer. This needs about 3 GB of free space while building and can take several minutes.

### 1. Install the required packages

On Arch, CachyOS, EndeavourOS or Manjaro:

```bash
sudo pacman -S --needed git base-devel rust nodejs npm webkit2gtk-4.1 tesseract tesseract-data-eng
```

If you already use `rustup`, leave `rust` out of that command.

If you don't have Sober yet:

```bash
flatpak install flathub org.vinegarhq.Sober
```

### 2. Download and install the app

```bash
git clone https://github.com/pedroestrele/gpo-fishing-linux.git
cd gpo-fishing-linux
./install-linux.sh
```

Run the script as your normal user, not with `sudo`.

### 3. Allow mouse and keyboard control, if asked

The macro clicks through a virtual mouse, which needs access to `/dev/uinput`. Many systems already allow it. If yours doesn't, the script prints the commands to run at the end. They are:

```bash
echo 'KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"' | sudo tee /etc/udev/rules.d/60-gpo-autofish.rules
sudo modprobe uinput && sudo udevadm control --reload && sudo udevadm trigger /dev/uinput
```

This lets programs you run create virtual mice and keyboards.

### 4. Check that everything works

Open Roblox in Sober, then run:

```bash
~/.local/bin/gpo-autofish --check
```

Every line should say `ok`. This test doesn't click anything.

## First-time setup

1. In GPO, put your **fishing rod in slot 1** and clear the rest of your hotbar.
2. Keep Sober **maximized, not fullscreen**. KDE hides the macro's status bar behind fullscreen windows.
3. Open **GPO Autofish** from your app menu. The **Setup** page should show the Roblox window as *detected*.
4. Stand at the water and **cast once by hand**.
5. While the blue minigame bar is on screen, open **Setup › Fishing bar area** and press **Auto-detect**.
6. Reel in, so that your line is out of the water.
7. Press **F1** to start.

The macro uses your real mouse and keyboard, so you can't use the computer for anything else while it fishes.

## Hotkeys

| Key | What it does |
| --- | --- |
| **F1** | Start or pause |
| **F2** | Edit the screen areas on top of the game |
| **F3** | Emergency stop (also closes the app) |
| **F4** | Show or hide the status bar |

You can change them in **Settings › Hotkeys**.

## Optional features

Turn these on in the **Features** page. When one needs a button position, press **Pick** and click that spot in the game.

- **Auto bait:** selects your bait before every cast. Pick the top bait in the rod menu.
- **Auto buy bait:** stand next to the bait barrel. Pick the **Confirm** and **Quantity** buttons, then choose how much to buy and how often. It also buys once every time you start the macro.
- **Store fruits:** stores a devil fruit when you catch one. Pick the **Store** button and keep the two fruit slots empty.
- **Discord webhook:** in Discord, go to *Channel Settings › Integrations › Webhooks* and copy the URL. Paste it into the app and press **Test**. Keep the URL private, because anyone who has it can post in your channel.

Fruit features read the "New Item" popup at the top of the screen. GPO's font is hard to read, so **some fruits may be missed**. To see what the app reads, press **Setup › Drop message area › Read now** while a popup is showing.

## Problems and fixes

| Problem | Try this |
| --- | --- |
| It sometimes casts and pulls the line back instantly | About 1 cast in 10 can fail like this. The macro casts again by itself after about 20 seconds. If it happens after a pause, reel in by hand before you resume. |
| Every cast is pulled in just before a fish bites | Raise **Settings › Timeouts › Wait for bite**. |
| It doesn't react to the blue bar | Run **Auto-detect** again while the bar is showing. If that fails, raise **Color tolerance** a little under **Settings › Bar recognition**. |
| It stops catching when a bait type runs out | The game doesn't switch to your next bait by itself. Select one, or turn on **Features › Auto bait**. |
| Roblox window "not found" | Make sure Roblox is open in Sober and not minimized. |
| The status bar isn't showing | Press **F4**, and use a maximized window instead of fullscreen. |
| It doesn't click or type | Do [step 3](#3-allow-mouse-and-keyboard-control-if-asked), then restart the app. |
| Screen capture fails | Run `./install-linux.sh` again. KDE only allows capture through the menu entry it creates, so don't move the installed program. |
| Hotkeys don't work | Another program may be using the key. Pick a different one in **Settings › Hotkeys**. |
| Text recognition is unavailable | Install `tesseract` and `tesseract-data-eng`, then restart the app. |

Still stuck? [Open an issue](https://github.com/pedroestrele/gpo-fishing-linux/issues) with the output of `~/.local/bin/gpo-autofish --check` and your distro. Logs are in `~/.config/gpo-autofish/logs`. Never post your `settings.json`, because it contains your Discord webhook URL.

## Update

The app doesn't update itself. Close it with **F3**, then run this in the folder you downloaded:

```bash
git pull
./install-linux.sh
```

## Uninstall

```bash
./install-linux.sh --uninstall
```

Your settings stay in `~/.config/gpo-autofish`. Delete that folder to remove them too.

To free up space without uninstalling, delete `src-tauri/target` and `node_modules` from the downloaded folder. They are recreated the next time you build.

## Credits and license

The original app is by Ariel and contributors: [arielldev/gpo-fishing](https://github.com/arielldev/gpo-fishing). Licensed under [MIT](LICENSE).
