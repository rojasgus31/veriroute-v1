import './globals.css';

export default function RootLayout({
  children,
}: {
  children: React.ReactNode;
}) {
  return (
    <html lang="en" className="dark" style={{ background: '#090d16', color: '#ffffff', colorScheme: 'dark' }}>
      <body style={{ background: '#090d16', color: '#ffffff', margin: 0, padding: 0, minHeight: '100vh' }}>
        {children}
      </body>
    </html>
  );
}
