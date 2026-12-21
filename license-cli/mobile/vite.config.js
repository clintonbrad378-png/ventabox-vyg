import { defineConfig } from "vite";

// Configuración estándar de Tauri 2: el puerto 1420 debe coincidir con
// build.devUrl de src-tauri/tauri.conf.json.
export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "0.0.0.0",
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
});
