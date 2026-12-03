export default function RootLayout({
  children,
}: {
  children: React.ReactNode;
}) {
  return (
    <html lang="en" style={{ background: '#090d16', color: '#ffffff', height: '100%' }}>
      <body style={{ background: '#090d16', color: '#ffffff', margin: 0, minHeight: '100%' }}>
        {children}
      </body>
    </html>
  );
}
