import "../styles/globals.css";
import ClientProviders from "./client-providers";

export const metadata = {
  title: "Polymarket Copy Trading",
  description: "Minimal control center for Polymarket copy trading.",
};

export default function RootLayout({
  children,
}: {
  children: React.ReactNode;
}) {
  return (
    <html lang="en">
      <body>
        <ClientProviders>{children}</ClientProviders>
      </body>
    </html>
  );
}
