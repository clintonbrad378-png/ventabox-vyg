import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

const host = process.env.TAURI_DEV_HOST;

export default defineConfig(async () => ({
  plugins: [react(), tailwindcss()],

  clearScreen: false,
  build: {
    // WebView antiguos (Android 9, tablet Lenovo TB-X505F) no entienden la
    // sintaxis moderna (??=, ?., ??, class fields…) y el módulo ni se ejecuta:
    // pantalla en blanco. esbuild baja la sintaxis; no toca APIs (ver index.html).
    target: "es2015",
  },
  server: {
    port: 1421,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1422,
        }
      : undefined,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
}));
