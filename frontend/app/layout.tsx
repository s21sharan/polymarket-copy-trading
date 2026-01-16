import "../styles/globals.css";
import Providers from "../providers";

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
        <Providers>{children}</Providers>
      </body>
    </html>
  );
}
