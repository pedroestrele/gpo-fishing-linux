// Loaded into KWin by gpo-autofish. Reports the game window to the app.
const SERVICE = "@SERVICE@";
const CLASSES = /^(org\.vinegarhq\.sober|sober|roblox)$/i;
let last = "";

function isGame(w) {
    return w.normalWindow && CLASSES.test(String(w.resourceClass));
}

function pick() {
    const games = workspace.windowList().filter(isGame);
    const active = games.find((w) => w.active);
    if (active) return active;
    const area = (w) => w.clientGeometry.width * w.clientGeometry.height;
    return games.sort((a, b) => area(b) - area(a))[0];
}

function report(force) {
    const w = pick();
    const a = workspace.activeWindow;
    const vs = workspace.virtualScreenGeometry;
    const g = w ? w.clientGeometry : null;
    const msg = JSON.stringify({
        game: w ? {
            id: String(w.internalId),
            x: Math.round(g.x), y: Math.round(g.y), w: Math.round(g.width), h: Math.round(g.height),
            visible: !w.minimized && (w.onAllDesktops || w.desktops.indexOf(workspace.currentDesktop) >= 0),
            active: w.active,
        } : null,
        active_pid: a ? a.pid : 0,
        screen: { x: Math.round(vs.x), y: Math.round(vs.y), w: Math.round(vs.width), h: Math.round(vs.height) },
    });
    if (!force && msg === last) return;
    last = msg;
    callDBus(SERVICE, "/bridge", "dev.gpofish.Bridge", "Update", msg);
}

function watch(w) {
    if (!isGame(w)) return;
    w.clientGeometryChanged.connect(() => report(false));
    w.minimizedChanged.connect(() => report(false));
}

workspace.windowList().forEach(watch);
workspace.windowAdded.connect((w) => { watch(w); report(false); });
workspace.windowRemoved.connect(() => report(false));
workspace.windowActivated.connect(() => report(false));
workspace.currentDesktopChanged.connect(() => report(false));
workspace.virtualScreenGeometryChanged.connect(() => report(false));
// Safety net for anything the signals miss (late window class, etc).
const timer = new QTimer();
timer.interval = 1000;
timer.timeout.connect(() => report(false));
timer.start();
report(true);
