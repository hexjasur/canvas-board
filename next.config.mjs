/** @type {import('next').NextConfig} */
const nextConfig = {
  // Lets the desktop build run the app as a small bundled Node server
  // (see src-tauri + scripts/standalone-postbuild.mjs) instead of needing
  // a full node_modules tree inside the installer.
  // Web/Docker build: a small Node server. Desktop build (DESKTOP_BUILD=1): plain
  // static files that Tauri serves; see scripts/desktop-build.mjs.
  output: process.env.DESKTOP_BUILD === '1' ? 'export' : 'standalone',
  serverExternalPackages: ['sharp'],
  devIndicators: false,
  allowedDevOrigins: ['8328-iw27jxubinnb55zb6mmq2-44d8b63b.us5.manus.computer', '127.0.0.1'],
};
export default nextConfig;
