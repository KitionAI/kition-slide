import { AArrowDownIcon as AArrowDown, AArrowUpIcon as AArrowUp, TextAlignCenterIcon as AlignCenter, TextAlignJustifyIcon as AlignJustify, TextAlignStartIcon as AlignLeft, TextAlignEndIcon as AlignRight, BaselineIcon as Baseline, BoldIcon as Bold, ClipboardPasteIcon as ClipboardPaste, CopyIcon as Copy, CaseSensitiveIcon as CaseSensitive, Columns2Icon as Columns2, SparklesIcon as Sparkles, HighlighterIcon as Highlighter, ImageIcon as Image, ListIndentDecreaseIcon as IndentDecrease, ListIndentIncreaseIcon as IndentIncrease, ItalicIcon as Italic, LayoutTemplateIcon as LayoutTemplate, ListIcon as List, ListOrderedIcon as ListOrdered, PaintBucketIcon as PaintBucket, PaintbrushIcon as Paintbrush, PenLineIcon as PenLine, RemoveFormattingIcon as RemoveFormatting, RotateCcwIcon as RotateCcw, Rows3Icon as Rows3, ScissorsIcon as Scissors, SquarePlusIcon as SquarePlus, StrikethroughIcon as Strikethrough, SubscriptIcon as Subscript, SuperscriptIcon as Superscript, TextCursorInputIcon as TextCursorInput, UnderlineIcon as Underline, MoveHorizontalIcon, MoveVerticalIcon, AlignVerticalJustifyCenterIcon, ShapesIcon as Shapes, ArrowRightLeftIcon as ArrowRightLeft, PilcrowIcon as Pilcrow, SwatchBookIcon as SwatchBook } from '@kition/tessera/icons/react'
import { MenuItem, MenuSeparator, RibbonButton, RibbonGroup, RibbonItem, RibbonRow, RibbonStack, toast } from '@kition/sdk/editor'
import { ComboInput } from '@kition/tessera/ui'
import { useSlides, type DocumentFacts, type FormatState } from '../slides'
import { useTools } from '../tools'
import { focusEditor } from '../focus'
import { ColorGrid, ColorPicker, CommandButton, RibbonMenu } from './common'
import { ShapesMenu } from './ShapeGallery'
import { selectEmptyPlaceholder } from '../pictureTarget'
import { keptForInsert } from '../hostAssets'
import { ArrangeMenu } from './ArrangeMenu'

/** The font sizes the size lists offer, in points. */
export const SIZES = [8, 9, 10, 10.5, 11, 12, 14, 16, 18, 20, 24, 28, 32, 36, 40, 44, 48, 54, 60, 66, 72, 80, 88, 96]
const SPACINGS = [1, 1.15, 1.5, 2, 2.5, 3]
const PICTURES = ['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg', 'bmp']

function base64(bytes: ArrayBuffer) {
  let text = ''
  const view = new Uint8Array(bytes)
  for (let index = 0; index < view.length; index += 0x8000) text += String.fromCharCode(...view.subarray(index, index + 0x8000))
  return btoa(text)
}

/** Picks a workspace picture through the host: its bytes as base64 and its name, or null when none was picked. */
export function usePicturePick() {
  const { host, t } = useSlides()
  const can = host.init.capabilities.includes('pick-file')
  const pick = async (): Promise<{ data: string; name: string | undefined } | null> => {
    try {
      const path = await host.pick('picture', PICTURES)
      if (!path) return null
      const { bytes } = await host.files.read(path)
      const name = path.split('/').pop()
      // Kept in the host's asset store first; a host that keeps none takes no picture (assets.ts).
      if (!(await keptForInsert(host, bytes, name, t))) return null
      return { data: base64(bytes), name }
    } catch (error) {
      toast('error', t('commandFailed'), error instanceof Error ? error.message : String(error))
      return null
    }
  }
  return { can, pick }
}

/** Picks a workspace picture through the host and inserts it on the current slide. */
export function usePictureInsert() {
  const { run, query } = useSlides()
  const { can, pick } = usePicturePick()
  const insert = async () => {
    const picked = await pick()
    if (!picked) return
    // Into the slide's empty content or picture placeholder, if it has one.
    await selectEmptyPlaceholder(query, run)
    await run('image.insert', picked)
  }
  return { can, insert }
}

/**
 * Format Painter: a click loads it for one object, a double click keeps
 * it loaded for object after object until Escape.
 */
export function FormatPainterButton() {
  const { run, enabled, format, t } = useSlides()
  return (
    <RibbonButton
      icon={Paintbrush}
      label={t('formatPainter')}
      size="small"
      pressed={format.painter === true}
      disabled={!enabled('format.painter')}
      onClick={(event) => void run('format.painter', event.detail >= 2 ? { sticky: true } : {})}
      data-testid="slides-cmd-format.painter"
    />
  )
}

/** The fonts the font lists offer: the theme's two, the one at the selection, then common ones. */
export function fontChoices(facts: DocumentFacts, format: FormatState) {
  return Array.from(new Set([facts.fonts?.major, facts.fonts?.minor, format.fontFamily, 'Inter', 'Arial', 'Helvetica', 'Georgia', 'Times New Roman', 'Courier New'].filter((font): font is string => Boolean(font))))
}

/** A font size typed into a size box: a number of points (comma or dot decimal), else null. */
export function typedSize(text: string) {
  const value = Number(text.trim().replace(',', '.'))
  return Number.isFinite(value) && value > 0 ? value : null
}

/**
 * The font box (Tessera's `ComboInput`), the ribbon's and the text bar's: the selection's font, a
 * font typed in, or one picked from the list, each row in its own face. The arrow and the list leave
 * the keyboard in the text (`keepFocus`), and while the list is open Up, Down,
 * PageUp and PageDown move through it from there and Enter picks the row moved to (`listKeys`);
 * Enter or Escape in the box gives the keyboard back.
 */
export function FontBox({ width, testId }: { width: number; testId: string }) {
  const { run, enabled, format, facts, t, session } = useSlides()
  const editingText = session.state?.editingText === true
  return (
    <ComboInput
      value={format.fontFamily ?? ''}
      options={fontChoices(facts, format).map((font) => ({ value: font, style: { fontFamily: font } }))}
      label={t('font')}
      width={width}
      keepFocus
      listKeys

      disabled={!enabled('format.bold')}
      onCommit={(family) => {
        if (family.trim()) void run('format.fontName', { fontFamily: family.trim() })
      }}
      onDone={() => focusEditor(editingText)}
      testId={testId}
    />
  )
}

/** The font size box (Tessera's `ComboInput`), the ribbon's and the text bar's: a size typed in or one of `SIZES`, its list keyboard-driven as the font box's. */
export function SizeBox({ width, testId }: { width: number; testId: string }) {
  const { run, enabled, format, t, session } = useSlides()
  const editingText = session.state?.editingText === true
  return (
    <ComboInput
      value={format.fontSize == null ? '' : String(format.fontSize)}
      options={SIZES.map((size) => ({ value: String(size), testId: `${testId}-${size}` }))}
      label={t('fontSize')}
      width={width}
      keepFocus
      listKeys

      disabled={!enabled('format.bold')}
      onCommit={(text) => {
        const size = typedSize(text)
        if (size != null) void run('format.fontSize', { fontSize: size })
      }}
      onDone={() => focusEditor(editingText)}
      testId={testId}
    />
  )
}

/** The section the current slide is in (sections are in deck order, each with its number of slides); -1 without sections. */
export function sectionAt(sections: ReadonlyArray<{ slides?: number }>, slide: number) {
  let end = 0
  for (let index = 0; index < sections.length; index += 1) {
    end += typeof sections[index].slides === 'number' ? (sections[index].slides as number) : 0
    if (slide < end) return index
  }
  return sections.length ? sections.length - 1 : -1
}

export function HomeTab() {
  const { run, enabled, format, facts, t, view, byId, setDialog, session } = useSlides()
  const section = sectionAt(facts.sections, session.state?.current ?? 0)
  const tools = useTools()
  const picture = usePictureInsert()
  const textOn = enabled('format.bold')
  const align = format.align ?? ''
  return (
    <>
      <RibbonGroup label={t('group.clipboard')} icon={ClipboardPaste}>
        <CommandButton command="edit.paste" icon={ClipboardPaste} label={t('paste')} size="large" params={{}} />
        <RibbonStack>
          <CommandButton command="edit.cut" icon={Scissors} label={t('cut')} />
          <CommandButton command="edit.copy" icon={Copy} label={t('copy')} />
          <FormatPainterButton />
        </RibbonStack>
      </RibbonGroup>

      <RibbonGroup label={t('group.slides')} icon={SquarePlus}>
        <CommandButton command="slide.new" icon={SquarePlus} label={t('newSlide')} size="large" params={{}} />
        <RibbonStack>
          <RibbonMenu icon={LayoutTemplate} label={t('layout')} disabled={!enabled('slide.layout')} testId="slides-layout">
            {facts.layouts.map((layout) => (
              <MenuItem key={layout.id} label={layout.name} onSelect={() => void run('slide.layout', { layout: layout.id })} testId={`slides-layout-${layout.id}`} />
            ))}
          </RibbonMenu>
          <CommandButton command="slide.reset" icon={RotateCcw} label={t('reset')} params={{}} />
          <RibbonMenu icon={Rows3} label={t('section')}>
            <MenuItem label={t('addSection')} onSelect={() => void run('section.add', {})} />
            <MenuItem label={t('sp.renameSection')} disabled={section < 0 || !enabled('section.rename')} onSelect={() => { const command = byId.get('section.rename'); if (command) setDialog(command, { index: section, name: facts.sections[section]?.name ?? '' }) }} testId="slides-section-rename" />
            <MenuSeparator />
            <MenuItem label={t('removeSection')} disabled={section < 0 || !enabled('section.remove')} onSelect={() => void run('section.remove', { index: section })} testId="slides-section-remove" />
            <MenuItem label={t('removeSections')} disabled={!facts.sections.length} onSelect={() => void run('section.removeAll', {})} />
          </RibbonMenu>
        </RibbonStack>
      </RibbonGroup>

      <RibbonGroup label={t('group.font')} icon={Baseline}>
        <RibbonStack>
          <RibbonRow>
            <RibbonItem>
              <FontBox width={132} testId="slides-font" />
            </RibbonItem>
            <RibbonItem>
              <SizeBox width={62} testId="slides-font-size" />
            </RibbonItem>
            <CommandButton command="format.increaseFontSize" icon={AArrowUp} label={t('grow')} size="icon" params={{}} />
            <CommandButton command="format.decreaseFontSize" icon={AArrowDown} label={t('shrink')} size="icon" params={{}} />
            <RibbonMenu icon={CaseSensitive} label={t('changeCase')} size="icon" disabled={!textOn}>{['sentence', 'lower', 'upper', 'title', 'toggle'].map((mode) => <MenuItem key={mode} label={mode} onSelect={() => void run('format.case', { mode })} />)}</RibbonMenu>
            <RibbonMenu icon={MoveHorizontalIcon} label={t('characterSpacing')} size="icon" disabled={!textOn}>{[-3, -1.5, 0, 3, 6].map((pt) => <MenuItem key={pt} label={`${pt} pt`} onSelect={() => void run('format.spacing', { spacing: pt })} />)}</RibbonMenu>
            <CommandButton command="format.clear" icon={RemoveFormatting} label={t('clearFormatting')} size="icon" params={{}} />
          </RibbonRow>
          <RibbonRow>
            <CommandButton command="format.bold" icon={Bold} label={t('bold')} size="icon" pressed={format.bold} params={{}} />
            <CommandButton command="format.italic" icon={Italic} label={t('italic')} size="icon" pressed={format.italic} params={{}} />
            <CommandButton command="format.underline" icon={Underline} label={t('underline')} size="icon" pressed={format.underline} params={{}} />
            <CommandButton command="format.strikethrough" icon={Strikethrough} label={t('strikethrough')} size="icon" pressed={format.strikethrough} params={{}} />
            <CommandButton command="format.superscript" icon={Superscript} label={t('superscript')} size="icon" pressed={format.superscript} params={{}} />
            <CommandButton command="format.subscript" icon={Subscript} label={t('subscript')} size="icon" pressed={format.subscript} params={{}} />
            <CommandButton command="format.textShadow" icon={Baseline} label={t('textShadow')} size="icon" params={{}} />
            <RibbonMenu icon={Baseline} label={t('fontColor')} size="icon" disabled={!textOn} swatch="#C00000" testId="slides-font-color">
              <ColorPicker onPick={(color) => void run('format.color', { color })} testId="slides-font-colors" />
            </RibbonMenu>
            <RibbonMenu icon={Highlighter} label={t('highlight')} size="icon" disabled={!textOn} swatch="#FFFF00">
              <MenuItem label={t('noHighlight')} onSelect={() => void run('format.highlight', {})} />
              <ColorGrid onPick={(color) => void run('format.highlight', { color })} testId="slides-highlights" />
            </RibbonMenu>
          </RibbonRow>
        </RibbonStack>
      </RibbonGroup>

      <RibbonGroup label={t('group.paragraph')} icon={AlignLeft}>
        <RibbonStack>
          <RibbonRow>
            <CommandButton command="format.bullets" icon={List} label={t('bullets')} size="icon" pressed={format.bullets} params={{}} />
            <CommandButton command="format.numbering" icon={ListOrdered} label={t('numbering')} size="icon" pressed={format.numbering} params={{}} />
            <CommandButton command="format.outdent" icon={IndentDecrease} label={t('outdent')} size="icon" params={{}} />
            <CommandButton command="format.indent" icon={IndentIncrease} label={t('indent')} size="icon" params={{}} />
            <RibbonMenu icon={MoveVerticalIcon} label={t('lineSpacing')} size="icon" disabled={!enabled('format.lineSpacing')}>
              {SPACINGS.map((lines) => (
                <MenuItem key={lines} label={lines.toFixed(lines % 1 ? 2 : 1)} onSelect={() => void run('format.lineSpacing', { lineSpacing: lines })} />
              ))}
            </RibbonMenu>
          </RibbonRow>
          <RibbonRow>
            <CommandButton command="format.alignLeft" icon={AlignLeft} label={t('alignLeft')} size="icon" pressed={align === 'left'} params={{}} />
            <CommandButton command="format.alignCenter" icon={AlignCenter} label={t('alignCenter')} size="icon" pressed={align === 'center'} params={{}} />
            <CommandButton command="format.alignRight" icon={AlignRight} label={t('alignRight')} size="icon" pressed={align === 'right'} params={{}} />
            <CommandButton command="format.justify" icon={AlignJustify} label={t('justify')} size="icon" pressed={align === 'justify'} params={{}} />
          </RibbonRow>
          <RibbonRow>
            <RibbonMenu icon={Columns2} label={t('columns')} size="icon" disabled={!textOn}>{[1, 2, 3].map((count) => <MenuItem key={count} label={String(count)} onSelect={() => void run('format.columns', { count })} />)}</RibbonMenu>
            <RibbonMenu icon={TextCursorInput} label={t('textDirection')} size="icon" disabled={!textOn}>{['horizontal', 'vertical', 'vertical270', 'stacked'].map((direction) => <MenuItem key={direction} label={direction} onSelect={() => void run('format.direction', { direction })} />)}</RibbonMenu>
            <RibbonMenu icon={AlignVerticalJustifyCenterIcon} label={t('alignText')} size="icon" disabled={!textOn}>{['top', 'center', 'bottom'].map((verticalAlign) => <MenuItem key={verticalAlign} label={verticalAlign} onSelect={() => void run('format.verticalAlign', { verticalAlign })} />)}</RibbonMenu>
            <CommandButton command="format.rtl" icon={ArrowRightLeft} label={t('rtl')} size="icon" params={{}} />
            <CommandButton command="format.paragraph" icon={Pilcrow} label={t('paragraphDialog')} size="icon" ask />
          </RibbonRow>
        </RibbonStack>
      </RibbonGroup>

      <RibbonGroup label={t('group.drawing')} icon={Shapes}>
        <ShapesMenu label={t('shapes')} />
        <RibbonButton icon={TextCursorInput} label={t('textBox')} size="large" pressed={tools.active === 'textBox'} onClick={() => tools.select('textBox')} data-testid="slides-tool-textBox" />
        <ArrangeMenu />
        <RibbonStack>
          <RibbonMenu icon={PaintBucket} label={t('shapeFill')} disabled={!enabled('shape.fill')} testId="slides-shape-fill">
            <ColorPicker none={{ label: t('noFill'), onPick: () => void run('shape.fill', { none: true }) }} onPick={(color) => void run('shape.fill', { color })} testId="slides-fills" />
          </RibbonMenu>
          <RibbonMenu icon={PenLine} label={t('shapeOutline')} disabled={!enabled('shape.line')} testId="slides-shape-outline">
            <ColorPicker none={{ label: t('noOutline'), onPick: () => void run('shape.line', { none: true }) }} onPick={(color) => void run('shape.line', { color })} testId="slides-outlines" />
          </RibbonMenu>
          <CommandButton command="shape.quickStyle" icon={SwatchBook} label={t('quickStyles')} ask />
        </RibbonStack>
      </RibbonGroup>

      {picture.can ? (
        <RibbonGroup label={t('group.images')} icon={Image}>
          <RibbonButton icon={Image} label={t('picture')} size="large" disabled={!enabled('image.insert')} onClick={() => void picture.insert()} />
        </RibbonGroup>
      ) : null}
      <RibbonGroup label={t('designIdeas')} icon={Sparkles}><RibbonButton icon={Sparkles} label={t('designIdeas')} size="large" onClick={() => view.setPane('designer')} /></RibbonGroup>
    </>
  )
}
