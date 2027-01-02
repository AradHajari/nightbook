import { describe, expect, test } from "vitest"
import { colourOf, inkOf, SECTIONS, UNSORTED } from "../../src/map/colours"
import { rgbOf, type Rgb } from "../../src/map/ink"

const light = (rgb: Rgb) => {
  const [r, g, b] = rgb.map((part) => {
    const value = part / 255
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4
  })
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}
const contrast = (a: string, b: string) => {
  const [dark, bright] = [light(rgbOf(a)), light(rgbOf(b))].sort((x, y) => x - y)
  return (bright + 0.05) / (dark + 0.05)
}

/** Those that people make get one of four. */
const OWN = ["Garden", "Boats", "Family", "Music", "Money", "Health", "School", "Travel"]

describe("the colours of the sections", () => {
  test.each([...SECTIONS, UNSORTED, ...OWN])("%s can be read by day and by night", (name) => {
    const { light, dark } = colourOf(name)
    expect(contrast(light, "#f4f4f0")).toBeGreaterThan(4.5)
    expect(contrast(dark, "#080910")).toBeGreaterThan(4.5)
    // A card stands out from the chat around it, and that is no black.
    expect(contrast(dark, "#202021")).toBeGreaterThan(4.5)
  })

  test("a name has the same colour however it is written", () => {
    expect(colourOf(" projects")).toBe(colourOf("Projects"))
    expect(colourOf("Garden")).toBe(colourOf("garden"))
    expect(new Set(OWN.map((name) => colourOf(name).light)).size).toBeGreaterThan(2)
    expect(inkOf("Projects")).toMatch(/^light-dark\(#\w{6}, #\w{6}\)$/)
  })
})
