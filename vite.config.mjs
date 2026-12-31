import { fileURLToPath } from "url";
import { dirname, resolve } from "path";
import { defineConfig } from "vite";

const __filename = fileURLToPath(import.meta.url);
const __dirname = dirname(__filename);

export default defineConfig({
    root: "frontend",

    server: {
        host: "127.0.0.1",
        port: 1420,
        strictPort: true
    },

    build: {
        outDir: "../dist",
        emptyOutDir: true,
        rollupOptions: {
            input: {
                main: resolve(__dirname, "frontend/index.html"),
                settings: resolve(__dirname, "frontend/settings.html")
            }
        }
    }
});
