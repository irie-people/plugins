import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Excalidraw lists a second place for each font, on esm.sh, after the one
// EXCALIDRAW_ASSET_PATH names. The page asks nothing of the internet, so the
// second place becomes this server too. Pinned to the code of 0.18.1: a
// version whose code differs stops the build here rather than slip by.
const FALLBACK =
  /("ASSETS_FALLBACK_URL",)`https:\/\/esm\.sh\/\$\{\w+\.PKG_NAME\?`\$\{\w+\.PKG_NAME\}@\$\{\w+\.PKG_VERSION\}`:"@excalidraw\/excalidraw"\}\/dist\/prod\/`/;

function fontsStayHere() {
  let replaced = false;
  return {
    name: "fonts-stay-here",
    transform(code, id) {
      if (!id.includes("@excalidraw/excalidraw/dist/prod/") || !code.includes('"ASSETS_FALLBACK_URL"')) return null;
      if (!FALLBACK.test(code)) this.error("Excalidraw's font fallback isn't where vite.config.js looks for it: check it before building.");
      replaced = true;
      return { code: code.replace(FALLBACK, '$1(window.location.origin+"/")'), map: null };
    },
    buildEnd(err) {
      if (!err && !replaced) this.error("Excalidraw's font fallback wasn't found, so the page would ask esm.sh for fonts.");
    },
  };
}

export default defineConfig({
  plugins: [react(), fontsStayHere()],
  // As Excalidraw's own docs ask of a Vite build.
  define: { "process.env.IS_PREACT": JSON.stringify("false") },
  build: {
    outDir: "dist",
    emptyOutDir: true,
    sourcemap: false,
    chunkSizeWarningLimit: 8000,
  },
});
