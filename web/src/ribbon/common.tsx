import { CommandButton, MenuItem, NumberField, RibbonMenu } from '@kition/sdk/editor'
import type { IconComponent } from '@kition/tessera/icons/react'
import { ColorGrid as SwatchGrid, ColorMenu, STANDARD_COLORS, THEME_SHADES, themeSwatches, type ColorSwatch, type ThemeColorRef } from '@kition/tessera/ui'
import { useEffect, useState } from 'react'
import { useSlides } from '../slides'
import { releaseField } from '../focus'

/** The theme's colors, in the order color menus show them (they follow theme changes); the standard colors are Tessera's. */
const THEME_COLORS = ['text1', 'background1', 'text2', 'background2', 'accent1', 'accent2', 'accent3', 'accent4', 'accent5', 'accent6']

/** The theme's scheme slot each theme color name shows (`text1` is the scheme's `dark1`, and so on). */
const SCHEME_SLOT: Record<string, string> = { text1: 'dark1', background1: 'light1', text2: 'dark2', background2: 'light2' }

/** The current theme's colors by name (`text1`, `accent1`…) as `#RRGGBB`, read again after every change. */
export function useThemeColors() {
  const { query, session } = useSlides()
  const [colors, setColors] = useState<Record<string, string>>({})
  const revision = session.change.revision
  useEffect(() => {
    let stale = false
    // `theme.colors` with no values only reads the scheme.
    // Each slot is the colour object it stores; a system colour shows the value it was saved with.
    void query<{ colors?: Record<string, { rgb?: string; last?: string }> }>('theme.colors', {}).then((answer) => {
      if (stale || !answer?.colors) return
      setColors(
        Object.fromEntries(
          THEME_COLORS.map((name) => {
            const colour = answer.colors?.[SCHEME_SLOT[name] ?? name]
            return [name, colour?.rgb ?? colour?.last ?? '']
          }),
        ),
      )
    })
    return () => {
      stale = true
    }
  }, [query, revision])
  return colors
}

/**
 * A colour as a command takes it: the colour object the slides store (`kdm.Color`), `{rgb}` or
 * `{theme, mods}` whose transforms' amounts are fractions (0.75 is 75%).
 */
export type PickedColor = { rgb: string } | { theme: string; mods?: Array<{ kind: string; amount: number }> }

/** A swatch's colour (a hex, `#RGB` or `#RRGGBB`, or a theme colour's name) as the colour object a command takes. */
export function colorObject(color: string): PickedColor {
  if (!color.startsWith('#')) return { theme: color }
  const hex = color.length === 4 ? `#${[...color.slice(1)].map((digit) => digit + digit).join('')}` : color
  return { rgb: hex.toUpperCase() }
}

/** A Tessera swatch's colour as a stored colour: its tint or shade (`lumMod`, `lumOff`, in 1/100000) as the transforms `luminanceMultiply` and `luminanceOffset` with fractions. */
export function storedColor(color: ThemeColorRef): PickedColor {
  if (typeof color === 'string') return colorObject(color)
  const mods = [{ kind: 'luminanceMultiply', amount: color.lumMod / 100000 }]
  if (color.lumOff) mods.push({ kind: 'luminanceOffset', amount: color.lumOff / 100000 })
  return { theme: color.scheme, mods }
}

/** The theme's colors as Tessera swatches: each picks its name (`accent2`), and with `shades` a row per tint or shade picks `{ scheme, lumMod, lumOff }` ([`storedColor`] makes it a stored colour), so what is colored follows a change of theme. */
function useThemeSwatches(shades: boolean): ColorSwatch<ThemeColorRef>[] {
  const { t } = useSlides()
  const colors = useThemeColors()
  return themeSwatches(
    THEME_COLORS.map((scheme) => ({ scheme, color: colors[scheme] ?? '', label: t(`color.${scheme}`) })),
    { shades: shades ? THEME_SHADES : [], label: (color, step) => t('color.shade', { color: color.label ?? color.scheme, shade: t(`color.${step.key}`) }) },
  )
}

/** A grid of color swatches (highlight, table colors, backgrounds): the standard colors (named by their hex), then the theme's colors as they are now (each picks its name). */
export function ColorGrid({ onPick, testId }: { onPick: (color: PickedColor, swatch: string) => void; testId: string }) {
  const theme = useThemeSwatches(false)
  // Without shades every swatch picks a string, a hex or a theme color's name: it goes to the command as a colour object.
  return <SwatchGrid<ThemeColorRef> colors={[...STANDARD_COLORS, ...theme]} onPick={(color) => typeof color === 'string' && onPick(colorObject(color), color)} testId={testId} />
}

/**
 * A color menu's body (shape fill, outline, font color): Tessera's `ColorMenu` with
 * an optional row that sets no color (No Fill, No Outline), the theme's colors with their tints and
 * shades (picking the theme's color, so the shape follows a change of theme), the standard colors,
 * and a hex field (`#RGB` or `#RRGGBB`) whose Apply stays off until it holds a color, and which is
 * marked (a red edge, `aria-invalid`) while it holds text that is no color; Enter applies it and the
 * menu closes as on any choice.
 */
export function ColorPicker({ onPick, none, testId }: { onPick: (color: PickedColor) => void; none?: { label: string; onPick: () => void; testId?: string }; testId: string }) {
  const { t } = useSlides()
  const theme = useThemeSwatches(true)
  return (
    <ColorMenu<ThemeColorRef>
      theme={theme}
      standard={STANDARD_COLORS}
      none={none}
      hexApply="valid"
      markBadHex
      more={false}
      labels={{ theme: t('color.theme'), standard: t('color.standard'), hex: t('color.hex'), hexPlaceholder: '#RRGGBB', apply: t('color.apply') }}
      onPick={(color) => onPick(storedColor(color))}
      testId={testId}
    />
  )
}

/**
 * A ribbon's number field (transition and animation timing, a table's row and column size, a
 * shape's size): Tessera's `NumberField` at the ribbon row's height. `value` null leaves it blank
 * (no transition, nothing to size); `mixed` leaves it blank as "Mixed" (objects of different
 * sizes). Blank or mixed, the arrows, the wheel and the label's scrub step nothing; a typed value
 * commits. It takes a typed value on Enter or when it is left, keeps `precision` digits apart from
 * the arrows' `step`, and runs `onCommit` once per change (a scrub of its label runs it once, on
 * release; a cancelled scrub or the value it shows, none). Its keys are its own, never the slide's
 * shortcuts; Enter and Escape give the keyboard back to the slide.
 */
export function RibbonNumber({ label, value, mixed, min, max, step, precision = 2, onCommit, disabled, width, icon, parse, format, testId }: {
  label: string
  value: number | null
  mixed?: boolean
  min: number
  max: number
  step: number
  precision?: number
  onCommit: (value: number) => void
  disabled?: boolean
  width?: number
  icon?: IconComponent
  parse?: (text: string) => number | null
  format?: (value: number) => string
  testId?: string
}) {
  const { session, t } = useSlides()
  return (
    <NumberField
      label={label}
      value={value}
      mixed={mixed}
      min={min}
      max={max}
      step={step}
      precision={precision}
      size="2xs"
      width={width}
      icon={icon}
      selectOnFocus
      disabled={disabled}
      parse={parse}
      format={format}
      onChange={(next, final) => {
        if (final && Number.isFinite(next)) onCommit(next)
      }}
      // A scrub runs nothing until its release (no live preview), so a cancelled one has nothing
      // to put back: Escape during it, the system taking the pointer, or a release where it
      // began (compared at the field's precision, also for an engine value with more digits)
      // lands no value and leaves no undo step. An entry left as it shows commits nothing either.
      onCancel={() => undefined}
      // A key typed into the field is the field's: NumberField lets the keys it does not use
      // bubble on to the editor's window handlers (kit-editor's frame, the slide's shortcuts),
      // which are not to act on keys from a text input.
      onKeyDown={(event) => event.stopPropagation()}
      onDone={() => {
        if (document.activeElement instanceof HTMLElement) releaseField(document.activeElement, session.state?.editingText)
      }}
      testId={testId}
    />
  )
}

export { CommandButton, MenuItem, RibbonMenu }
