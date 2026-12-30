import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { IS_LINUX } from "./lib/platform";
import "./index.css";
import Hud from "./windows/Hud";
import Panel from "./windows/Panel";
import Overlay from "./windows/Overlay";
import Guide from "./windows/Guide";

const view = new URLSearchParams(window.location.search).get("view") ?? "panel";

const Root = view === "hud" ? Hud : view === "overlay" ? Overlay : view === "guide" ? Guide : Panel;

// WebKitGTK ignores -webkit-app-region, so drag the window by hand there.
if (IS_LINUX) {
  document.addEventListener("mousedown", (e) => {
    const zone = (e.target as Element).closest(".drag, .no-drag");
    if (e.button === 0 && zone?.classList.contains("drag")) getCurrentWindow().startDragging();
  });
}

document.addEventListener("contextmenu", (e) => e.preventDefault());

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <Root />
  </React.StrictMode>,
);
