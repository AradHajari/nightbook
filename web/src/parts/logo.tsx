/** A V drawn as a constellation. */
export function Logo({ size = 22 }: { size?: number }) {
  return (
    <svg className="logo" width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
      <path d="M6.3 7.3l4.5 9.2M17.9 7l-4.6 9.4" />
      <circle cx="5" cy="5" r="2.4" />
      <circle cx="12" cy="19" r="2.4" />
      <circle cx="19" cy="5" r="1.7" />
    </svg>
  )
}
