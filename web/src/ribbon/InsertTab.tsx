import { AudioLinesIcon as AudioLines, CalendarClockIcon as CalendarClock, CaseSensitiveIcon as CaseSensitive, CopyPlusIcon as CopyPlus, FileInputIcon as FileInput, HashIcon as Hash, ImageIcon as Image, LinkIcon as Link, MousePointerClickIcon as MousePointerClick, OmegaIcon as Omega, PanelTopIcon as PanelTop, SigmaIcon as Sigma, SquareFunctionIcon as SquareFunction, SquarePlusIcon as SquarePlus, TableIcon as Table, TextCursorInputIcon as TextCursorInput, VideoIcon as Video, WorkflowIcon as Workflow, ShapesIcon as Shapes } from '@kition/tessera/icons/react'
import { ChartInsertMenu, RibbonButton, RibbonGroup, RibbonStack } from '@kition/sdk/editor'
import { useSlides } from '../slides'
import { useTools } from '../tools'
import { CommandButton } from './common'
import { IconsMenu, ShapesMenu } from './ShapeGallery'
import { TableMenu } from './TableGrid'
import { usePictureInsert } from './HomeTab'
import { useMediaInsert } from './useMediaInsert'

/**
 * Insert: each group's commands under their names. The rarer ones of a group stand small, stacked
 * beside its main button, so the tab keeps its labels in a narrower window. New Comment is Review's
 * (and the top bar's, the context menu's and Cmd+Alt+M's).
 */
export function InsertTab() {
  const { enabled, t, setDialog, byId } = useSlides()
  const tools = useTools()
  const picture = usePictureInsert()
  const audio = useMediaInsert('audio')
  const video = useMediaInsert('video')
  // An equation is a text box holding one to edit; Symbol picks a character.
  const equation = () => {
    const command = byId.get('textBox.insert')
    if (command) setDialog({ ...command, title: t('equation'), params: '{text}' }, { text: 'a² + b² = c²', frame: { x: 330, y: 245, width: 300, height: 50 } })
  }
  return (
    <>
      <RibbonGroup label={t('group.slides')} icon={SquarePlus}>
        <CommandButton command="slide.new" icon={SquarePlus} label={t('newSlide')} size="large" params={{}} />
        <RibbonStack>
          <CommandButton command="slide.duplicate" icon={CopyPlus} label={t('duplicateSlide')} params={{}} />
          <CommandButton command="slide.fromOutline" icon={FileInput} label={t('slidesFromOutline')} ask />
        </RibbonStack>
      </RibbonGroup>
      <RibbonGroup label={t('group.tables')} icon={Table}>
        <TableMenu />
      </RibbonGroup>
      <RibbonGroup label={t('group.images')} icon={Image}>
        <RibbonButton icon={Image} label={t('picture')} size="large" disabled={!picture.can || !enabled('image.insert')} onClick={() => void picture.insert()} data-testid="slides-insert-picture" />
      </RibbonGroup>
      <RibbonGroup label={t('group.illustrations')} icon={Shapes}>
        <ShapesMenu label={t('shapes')} />
        <IconsMenu label={t('icons')} />
        <RibbonStack>
          <CommandButton command="smartGraphic.insert" icon={Workflow} label={t('smartGraphic')} ask />
          <ChartInsertMenu testId="slides-chart" size="small" />
        </RibbonStack>
      </RibbonGroup>
      <RibbonGroup label={t('group.links')} icon={Link}>
        <RibbonStack>
          <CommandButton command="link.insert" icon={Link} label={t('link')} />
          <CommandButton command="actionButton.insert" icon={MousePointerClick} label={t('action')} ask />
        </RibbonStack>
      </RibbonGroup>
      <RibbonGroup label={t('group.text')} icon={TextCursorInput}>
        <RibbonButton icon={TextCursorInput} label={t('textBox')} size="large" pressed={tools.active === 'textBox'} onClick={() => tools.select('textBox')} data-testid="slides-insert-textBox" />
        <RibbonStack>
          <CommandButton command="artText.insert" icon={CaseSensitive} label={t('artText')} params={{}} />
          <CommandButton command="slide.headerFooter" icon={PanelTop} label={t('headerFooter')} ask />
        </RibbonStack>
        <RibbonStack>
          <CommandButton command="field.insertSlideNumber" icon={Hash} label={t('slideNumber')} params={{}} />
          <CommandButton command="field.insertDateTime" icon={CalendarClock} label={t('dateTime')} params={{}} />
        </RibbonStack>
      </RibbonGroup>
      <RibbonGroup label={t('group.symbols')} icon={Sigma}>
        <RibbonStack>
          <RibbonButton icon={SquareFunction} label={t('equation')} disabled={!enabled('textBox.insert')} onClick={equation} data-testid="slides-insert-equation" />
          <CommandButton command="symbol.insert" icon={Omega} label={t('symbol')} ask />
        </RibbonStack>
      </RibbonGroup>
      <RibbonGroup label={t('group.media')} icon={Video}>
        <RibbonStack>
          <RibbonButton icon={Video} label={t('video')} disabled={!video.can} onClick={() => void video.insert()} data-testid="slides-insert-video" />
          <RibbonButton icon={AudioLines} label={t('audio')} disabled={!audio.can} onClick={() => void audio.insert()} data-testid="slides-insert-audio" />
        </RibbonStack>
      </RibbonGroup>
    </>
  )
}
