const drawings = {
  search: "M8.75 14.5a5.75 5.75 0 1 0 0-11.5 5.75 5.75 0 0 0 0 11.5ZM13 13l4 4",
  settings:
    "M3 6.5h7M14.5 6.5H17M3 13.5h2.5M10 13.5h7M12.25 8.75a2.25 2.25 0 1 0 0-4.5 2.25 2.25 0 0 0 0 4.5ZM7.75 15.75a2.25 2.25 0 1 0 0-4.5 2.25 2.25 0 0 0 0 4.5Z",
  more: "M5 10h.01M10 10h.01M15 10h.01",
  close: "m5 5 10 10M15 5 5 15",
  back: "M12 4.5 6.5 10l5.5 5.5",
  open: "M8 4.5 13.5 10 8 15.5",
  plus: "M10 4v12M4 10h12",
  minus: "M4 10h12",
  list: "M4 5.5h12M7 10h9M7 14.5h9",
  map: "M10 8.25a1.75 1.75 0 1 0 0 3.5 1.75 1.75 0 0 0 0-3.5ZM8.6 9 5 6.25M11.5 9l3-3M10 11.75V16M4.75 6h.01M14.75 5.75h.01M10 16.25h.01",
  whole: "M3.5 7V3.5H7M13 3.5h3.5V7M16.5 13v3.5H13M7 16.5H3.5V13",
  grow: "M11.5 3.5h5v5M16.5 3.5l-5.25 5.25M8.5 16.5h-5v-5M3.5 16.5l5.25-5.25",
  check: "m4.5 10.5 3.75 3.75L15.5 6.5",
  forget: "M3 10s2.6-4.5 7-4.5S17 10 17 10s-2.6 4.5-7 4.5S3 10 3 10ZM4.5 15.5l11-11",
  copy: "M7.5 7.5h8.75v8.75H7.5zM4.75 12.5h-1V3.75h8.75v1",
  computer: "M4.5 4.5h11v8h-11zM2.5 15.5h15",
  git: "M6 7.25v5.5M6 7.25a1.75 1.75 0 1 0 0-3.5 1.75 1.75 0 0 0 0 3.5ZM6 16.25a1.75 1.75 0 1 0 0-3.5 1.75 1.75 0 0 0 0 3.5ZM14 8.75a1.75 1.75 0 1 0 0-3.5 1.75 1.75 0 0 0 0 3.5ZM14 8.75c0 2.75-3.5 3-6.5 4.25",
  tailscale: "M4 5.5h.01M10 5.5h.01M16 5.5h.01M4 10h12M10 10v5M4 15h.01M16 15h.01M10 15h.01",
  folder: "M3 15.5v-11h5l1.75 2H17v9H3Z",
  s3: "M4 5.5 5.5 16h9L16 5.5M4 5.5c0 1 2.7 1.75 6 1.75s6-.75 6-1.75-2.7-1.75-6-1.75S4 4.5 4 5.5Z",
} as const

export type IconName = keyof typeof drawings

export function Icon({ name, size = 20 }: { name: IconName; size?: number }) {
  return (
    <svg className="icon" width={size} height={size} viewBox="0 0 20 20" aria-hidden="true">
      <path d={drawings[name]} />
    </svg>
  )
}
