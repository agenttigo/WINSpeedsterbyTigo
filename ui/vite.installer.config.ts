import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { existsSync, renameSync } from "node:fs";
import { resolve } from "node:path";

export default defineConfig({
  plugins: [
    react(),
    tailwindcss(),
    {
      name: "rename-installer-html",
      closeBundle() {
        const src = resolve(__dirname, "dist-installer/installer.html");
        const dst = resolve(__dirname, "dist-installer/index.html");
        if (existsSync(src)) {
          renameSync(src, dst);
        }
      },
    },
  ],
  clearScreen: false,
  server: {
    port: 1421,
    strictPort: true,
    host: "localhost",
  },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    target: "es2022",
    outDir: "dist-installer",
    emptyOutDir: true,
    rollupOptions: {
      input: resolve(__dirname, "installer.html"),
    },
  },
});
