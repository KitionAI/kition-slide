import { useEffect, useMemo, useState } from 'react'
import { ALargeSmallIcon as ALargeSmall, PaintbrushIcon as Paintbrush, PaletteIcon as Palette, RectangleHorizontalIcon as RectangleHorizontal } from '@kition/tessera/icons/react'
import { MenuItem, MenuSeparator, RibbonGroup, RibbonButton, CommandItem } from '@kition/base/editor'
import { listedSet, usePresentationColors, type SchemeColor } from '../colorSets'
import { useSlides } from '../slides'
import { ColorsMenu } from './ColorsMenu'
import { ColorGrid, RibbonMenu } from './common'
import { themeIcon } from './themeIcon'
import { RibbonGallery } from './RibbonGallery'

type Themes = { themes: Array<{ name: string; colors: Array<{ rgb: string }> }>; colorSchemes: Array<{ name: string; colors: SchemeColor[] }>; fontSchemes: Array<{ name: string; major: string; minor: string }> }

export function DesignTab() {
  const { run, enabled, query, t, facts } = useSlides()
  const [themes, setThemes] = useState<Themes>({ themes: [], colorSchemes: [], fontSchemes: [] })
  useEffect(() => {
    void query<Themes>('theme.list').then((value) => value && setThemes(value))
  }, [query])
  const builtIn = useMemo(() => themes.colorSchemes.map(listedSet), [themes])
  const present = usePresentationColors()
  return (
    <>
      <RibbonGroup label={t('group.themes')} icon={Palette}>
        <RibbonGallery
          items={themes.themes}
          keyOf={(theme) => theme.name}
          pressed={facts.theme ?? null}
          shown={6}
          testId="slides-themes"
          cell={(theme) => <RibbonButton key={theme.name} icon={themeIcon(theme.name, theme.colors.map((color) => color.rgb))} label={theme.name} size="large" pressed={facts.theme === theme.name} disabled={!enabled('theme.set')} onClick={() => void run('theme.set', { name: theme.name })} data-testid={`slides-theme-${theme.name}`} />}
        />
      </RibbonGroup>
      <RibbonGroup label={t('group.variants')} icon={Paintbrush}>
        <RibbonMenu icon={Palette} label={t('themeColors')} size="large" disabled={!enabled('theme.colors')} testId="slides-theme-colors">
          <ColorsMenu builtIn={builtIn} present={present} />
        </RibbonMenu>
        <RibbonMenu icon={ALargeSmall} label={t('themeFonts')} size="large" disabled={!enabled('theme.fonts')}>
          {themes.fontSchemes.map((scheme) => (
            <MenuItem key={scheme.name} label={`${scheme.name} (${scheme.major} / ${scheme.minor})`} onSelect={() => void run('theme.fonts', { name: scheme.name })} />
          ))}
        </RibbonMenu>
      </RibbonGroup>
      <RibbonGroup label={t('group.customize')} icon={RectangleHorizontal}>
        <RibbonMenu icon={RectangleHorizontal} label={t('slideSize')} size="large" disabled={!enabled('slide.size')}>
          <MenuItem label={t('widescreen')} onSelect={() => void run('slide.size', { preset: 'widescreen' })} />
          <MenuItem label={t('standard')} onSelect={() => void run('slide.size', { preset: 'standard' })} />
          <CommandItem command="slide.size" ask />
        </RibbonMenu>
        <RibbonMenu icon={Paintbrush} label={t('background')} size="large" disabled={!enabled('slide.background')}>
          <MenuItem label={t('resetBackground')} onSelect={() => void run('slide.background', { reset: true })} />
          <ColorGrid onPick={(color) => void run('slide.background', { color })} testId="slides-backgrounds" />
          <MenuSeparator />
          <CommandItem command="slide.hideBackgroundGraphics" label={t('hideBackgroundGraphics')} params={{}} />
        </RibbonMenu>
      </RibbonGroup>
    </>
  )
}
