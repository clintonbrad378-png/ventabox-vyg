import { useEffect, useRef } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";

export function useKeyboardShortcuts(handlers = {}) {
  const handlersRef = useRef(handlers);
  handlersRef.current = handlers;

  useEffect(() => {
    function handler(e) {
      const h = handlersRef.current;
      if (h[e.key] && !e.ctrlKey && !e.metaKey && !e.altKey) {
        h[e.key](e);
      }
      if (e.ctrlKey || e.metaKey) {
        const key = e.key.toLowerCase();
        if (e.metaKey && e.ctrlKey && key === "f") {
          e.preventDefault();
          toggleFullscreen();
        } else if (key === "f" && h["ctrl+f"]) {
          e.preventDefault();
          h["ctrl+f"](e);
        } else if (key === "n" && h["ctrl+n"]) {
          e.preventDefault();
          h["ctrl+n"](e);
        }
      }
      if (e.key === "F11") {
        e.preventDefault();
        toggleFullscreen();
      }
      if (e.key === "F5" && h["f5"]) {
        e.preventDefault();
        h["f5"](e);
      }
    }

    document.addEventListener("keydown", handler);
    return () => document.removeEventListener("keydown", handler);
  }, []);
}

async function toggleFullscreen() {
  try {
    const win = getCurrentWindow();
    const isFull = await win.isFullscreen();
    await win.setFullscreen(!isFull);
  } catch (_) {}
}

export { toggleFullscreen };
