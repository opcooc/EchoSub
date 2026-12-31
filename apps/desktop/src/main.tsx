import { getCurrentWindow } from "@tauri-apps/api/window";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { OverlayApp } from "./components/subtitle/OverlayApp";
import { initEventBridge } from "./lib/eventBridge";
import { detectTauri } from "./lib/ipc";
import "@fontsource-variable/geist";
import "./styles/app.css";

function isOverlayWindow(): boolean {
  try {
    const params = new URLSearchParams(window.location.search);
    if (params.get("window") === "overlay") return true;
  } catch {
    // ignore malformed query strings
  }
  if (detectTauri()) {
    try {
      return getCurrentWindow().label === "overlay";
    } catch {
      return false;
    }
  }
  return false;
}

const rootElement = document.getElementById("root");
if (!rootElement) {
  throw new Error("Root element #root not found");
}

if (!detectTauri()) {
  // Plain browser preview has no Rust backend / native engines: show a clear
  // notice instead of fabricated demo data.
  createRoot(rootElement).render(
    <StrictMode>
      <div className="flex min-h-screen items-center justify-center bg-background p-8 text-foreground">
        <div className="flex max-w-md flex-col gap-2 text-center">
          <h1 className="text-base font-semibold">EchoSub 需要桌面端运行环境</h1>
          <p className="text-sm text-muted">
            请通过 Tauri 启动应用：在 apps/desktop 下运行 pnpm tauri dev。
          </p>
        </div>
      </div>
    </StrictMode>,
  );
} else {
  const disposeBridge = initEventBridge();
  if (import.meta.hot) {
    import.meta.hot.dispose(() => {
      disposeBridge();
    });
  }
  createRoot(rootElement).render(
    <StrictMode>{isOverlayWindow() ? <OverlayApp /> : <App />}</StrictMode>,
  );
}
