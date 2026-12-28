/**
 * Design › Colors › Customize Colors…: the presentation's twelve theme colours, each changed from its
 * swatch, under a name. Save puts them in the presentation (`theme.colors`, one undo step) and keeps
 * them with the person's own sets (`colorSets.ts`) for other presentations. It starts from the
 * colours the presentation has; under the name of a kept set, it changes that set.
 */
import { useEffect, useState } from 'react'
import { Button, Dialog, TextInput, toast } from '@kition/base/editor'
import { ColorMenu, Field, MenuButton, SwatchButton } from '@kition/tessera/ui'
import { SCHEME_SLOTS, schemeHex, usePresentationColors, type ColorSet, type SchemeSlot } from './colorSets'
import { returnKeyboardLater } from './focus'
import { useSlides } from './slides'

/** The longest name a set takes. */
const LONGEST_NAME = 60

export function ColorsDialog({ onClose }: { onClose: () => void }) {
  const { t, run, query, view } = useSlides()
  const own = view.colorSets
  const present = usePresentationColors()
  const [builtIn, setBuiltIn] = useState<string[]>([])
  useEffect(() => {
    void query<{ colorSchemes: ColorSet[] }>('theme.list').then((list) => list && setBuiltIn(list.colorSchemes.map((scheme) => scheme.name.toLowerCase())))
  }, [query])
  const [changed, setChanged] = useState<Partial<ColorSet['colors']>>({})
  const [typed, setTyped] = useState<string | null>(null)

  const kept = (name: string) => own.sets.some((set) => set.name === name)
  /** The first "Custom 1", "Custom 2"… no kept set has. */
  const newName = () => {
    let number = 1
    while (kept(t('colorSet.newName', { number }))) number += 1
    return t('colorSet.newName', { number })
  }
  const text = typed ?? (present && kept(present.name) ? present.name : newName())
  const name = text.trim()
  const taken = builtIn.includes(name.toLowerCase())
  const ready = present !== null && name !== '' && !taken

  const close = () => {
    onClose()
    returnKeyboardLater()
  }
  const save = async () => {
    if (!ready) return
    const set: ColorSet = { name, colors: { ...present.colors, ...changed } }
    // A refused change is said by `run`; the dialog stays with what was chosen.
    if ((await run('theme.colors', set)) == null) return
    if (!own.keep(set)) toast('error', t('colorSet.notKept'))
    close()
  }

  const slot = (key: SchemeSlot) => {
    const color = schemeHex(changed[key] ?? present?.colors[key])
    const label = t(`color.${key}`)
    const testId = `slides-colors-slot-${key}`
    return (
      <div key={key} className="slides-color-slot">
        <span>{label}</span>
        <MenuButton
          label={label}
          portal
          menuTestId={`${testId}-menu`}
          trigger={({ open, toggle }) => (
            <SwatchButton color={color || null} label={color} size="xs" type="button" aria-label={`${label}, ${color}`} aria-expanded={open} disabled={!present} onClick={toggle} data-testid={testId} />
          )}
        >
          <ColorMenu
            value={color || null}
            hexApply="valid"
            markBadHex
            theme={null}
            labels={{ standard: t('color.standard'), hex: t('color.hex'), hexPlaceholder: '#RRGGBB', apply: t('color.apply') }}
            onPick={(rgb) => setChanged((now) => ({ ...now, [key]: { rgb: rgb.toUpperCase() } }))}
            testId={`${testId}-colors`}
          />
        </MenuButton>
      </div>
    )
  }

  return (
    <Dialog
      title={t('colorSet.title')}
      onClose={close}
      testId="slides-colors-dialog"
      actions={
        <>
          <Button variant="ghost" onClick={close}>
            {t('cancel')}
          </Button>
          <Button variant="primary" disabled={!ready} onClick={() => void save()} data-testid="slides-colors-save">
            {t('colorSet.save')}
          </Button>
        </>
      }
    >
      <form
        className="slides-link-form"
        onSubmit={(event) => {
          event.preventDefault()
          void save()
        }}
      >
        <div className="slides-color-slots">{SCHEME_SLOTS.map(slot)}</div>
        <Field label={t('colorSet.name')} error={taken ? t('colorSet.nameBuiltIn') : undefined} hint={kept(name) ? t('colorSet.nameReplaces') : undefined}>
          {({ id, describedBy, invalid }) => (
            <TextInput id={id} aria-describedby={describedBy} aria-invalid={invalid} maxLength={LONGEST_NAME} value={text} onChange={(event) => setTyped(event.target.value)} data-testid="slides-colors-name" />
          )}
        </Field>
      </form>
    </Dialog>
  )
}
