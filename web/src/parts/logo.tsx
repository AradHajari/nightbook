/** An N drawn as a constellation. */
export function Logo({ size = 22 }: { size?: number }) {
  return (
    <svg className="logo" width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
      <path d="M5 16.2V8M7 6.8l10 10.4M19 15.8V7.5" />
      <circle cx="5" cy="5" r="2.4" />
      <circle cx="5" cy="19" r="1.7" />
      <circle cx="19" cy="19" r="2.4" />
      <circle cx="19" cy="5" r="1.5" />
    </svg>
  )
}
