/**
 * Design › Colors: the colour sets, each with its colours beside its name and a check mark on the
 * one the open presentation uses. A presentation with colours of no listed set (from a file, or set
 * by a command) has a row of its own; a person's own sets come before the built-in ones.
 */
import { MenuItem, MenuSeparator } from '@kition/base/editor'
import { PaletteIcon as Palette, TrashIcon as Trash } from '@kition/tessera/icons/react'
import { MenuGroup, MenuRow } from '@kition/tessera/ui'
import { SCHEME_SLOTS, sameColors, schemeHex, type ColorSet } from '../colorSets'
import { useSlides } from '../slides'

/** The slots a row shows: all but the two link colours. */
const SHOWN = SCHEME_SLOTS.slice(0, 10)

const swatches = (set: ColorSet) => (
  <span className="slides-color-set">
    {SHOWN.map((slot) => <i key={slot} style={{ background: schemeHex(set.colors[slot]) }} />)}
  </span>
)

export function ColorsMenu({ builtIn, present }: { builtIn: readonly ColorSet[]; present: ColorSet | null }) {
  const { run, t, view } = useSlides()
  const own = view.colorSets
  const used = (set: ColorSet) => present !== null && set.name === present.name && sameColors(set, present)
  const listed = [...own.sets, ...builtIn].some(used)
  const row = (set: ColorSet, params: Record<string, unknown>, testId: string) => (
    <MenuItem key={set.name} label={set.name || t('colorSet.unnamed')} checked={used(set)} art={swatches(set)} onSelect={() => void run('theme.colors', params)} testId={testId} />
  )
  return (
    <>
      {present && !listed ? (
        <MenuGroup label={t('colorSet.present')}>
          {row(present, { colors: present.colors }, 'slides-colors-present')}
        </MenuGroup>
      ) : null}
      {own.sets.length > 0 ? (
        <MenuGroup label={t('colorSet.own')} testId="slides-colors-own">
          {own.sets.map((set) => (
            <MenuRow key={set.name} label={set.name}>
              {row(set, { name: set.name, colors: set.colors }, `slides-colors-own-${set.name}`)}
              <MenuItem icon={Trash} iconOnly keepOpen label={t('colorSet.remove', { name: set.name })} onSelect={() => own.remove(set.name)} testId={`slides-colors-remove-${set.name}`} />
            </MenuRow>
          ))}
        </MenuGroup>
      ) : null}
      <MenuGroup label={t('colorSet.builtIn')}>
        {builtIn.map((set) => row(set, { name: set.name }, `slides-colors-${set.name}`))}
      </MenuGroup>
      <MenuSeparator />
      <MenuItem icon={Palette} label={t('colorSet.customize')} onSelect={() => view.setColorsDialog(true)} testId="slides-colors-customize" />
    </>
  )
}
