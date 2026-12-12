/** The Kestrel mark: a raptor in a stoop, head detached like a sighting dot. */
export function KestrelGlyph({ size = 16, className = "", color = "currentColor" }: { size?: number; className?: string; color?: string }) {
  return (
    <svg viewBox="0 0 24 24" width={size} height={size} className={className} aria-hidden fill={color}>
      <path d="M12 3.2 13.15 5.6 12 6.7 10.85 5.6Z" />
      <path d="M1.4 8.2 12 10.8 22.6 8.2 16.6 12 18 12.3 14.2 13.7 12 21.4 9.8 13.7 6 12.3 7.4 12Z" />
    </svg>
  );
}
