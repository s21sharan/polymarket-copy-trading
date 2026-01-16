/** @type {import('next').NextConfig} */
const nextConfig = {
  reactStrictMode: true,
  eslint: {
    dirs: ["app", "components", "hooks", "lib", "providers", "utils"],
  },
};

export default nextConfig;
