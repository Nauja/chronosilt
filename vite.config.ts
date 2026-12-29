import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
export default defineConfig({
  plugins: [react()],
  base: './',
  // Of everything Cargo writes, only the finished WebAssembly module matters: the page reloads after `npm run wasm`.
  server: { watch: { ignored: ['**/target/{debug,release,tmp,host,armv7a-none-eabihf}/**', '**/target/**/{deps,build,incremental,.fingerprint}/**'] } },
});
