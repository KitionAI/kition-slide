/**
 * The slide's context menu: opened by a right-click on the
 * slide (Ctrl+click on the Mac), Shift+F10 or the menu key, at the pointer (else at the selection).
 * The engine has chosen what it is for by then; its rows are `contextMenus.ts`'s. It stays while the
 * pointer leaves it, closes on Escape, a press outside it, a scroll, the window resizing or losing
 * the focus, and on a choice, and keeps inside the window. A submenu opens on hover, a click, Right,
 * Enter or Space, and closes on Left or Escape (the flyout only). When the menu closes the slide has
 * the keyboard again: the text being edited, else the editor's frame (`onClose`), before a choice
 * runs.
 *
 * Built from Tessera's `ContextMenu`, `MenuItem`, `MenuRow`, `SubMenu` and `MenuSeparator`: the top
 * row of Cut, Copy, Paste and Paste Text Only is a `MenuRow` of icon-only items, and so is a
 * row with a smaller second choice beside it (Ungroup beside Group). While a text shape is
 * selected the editor's text field takes the keyboard back after each pointer release; the menu
 * holds it while open (`holdFocus`), so its keys are not typed on the slide.
 */
import { useEffect, useMemo, useState, type ReactNode } from 'react'
import { ContextMenu, MenuItem, MenuRow, SubMenu, useMenuClose } from '@kition/tessera/ui'
import { MenuSeparator, isMac } from '@kition/base/editor'
import { useSlides } from './slides'
import { usePicturePick } from './ribbon/HomeTab'
import { ColorGrid } from './ribbon/common'
import { menuModel, type ContextTarget, type MenuAction, type MenuEntry, type MenuModel } from './contextMenus'

/** An open menu: what the engine said it is for, and where on the page it opens. */
export type OpenMenu = ContextTarget & { client: { x: number; y: number } }

/** The editor's text field: while the menu is open it does not take the keyboard back. */
const textSink = (element: Element) => element.classList.contains('kui-text-sink')

/** One choice; `ids` starts its test id. */
function row(action: MenuAction, ids: string, iconOnly = false) {
  return (
    <MenuItem
      key={action.id}
      icon={action.icon}
      label={action.label}
      shortcut={iconOnly ? undefined : action.shortcut}
      checked={action.checked}
      disabled={action.disabled}
      iconOnly={iconOnly}
      onSelect={action.run}
      testId={`${ids}${action.id}`}
    />
  )
}

/** Something other than rows (a grid of colors): a pick closes the menu first, then acts. */
function Panel({ render }: { render: (pick: (act: () => void) => void) => unknown }) {
  const close = useMenuClose()
  return <>{render((act) => {
    close()
    act()
  }) as ReactNode}</>
}

/** The rows of one level of the menu. */
function entries(items: MenuEntry[], ids: string): ReactNode[] {
  return items.map((item, index) => {
    switch (item.kind) {
      case 'separator':
        return <MenuSeparator key={`separator-${index}`} />
      case 'panel':
        return <Panel key={item.id} render={item.render} />
      case 'submenu':
        return (
          <SubMenu key={item.id} label={item.label} icon={item.icon} disabled={item.disabled || item.entries.length === 0} testId={`${ids}${item.id}`}>
            {entries(item.entries, ids)}
          </SubMenu>
        )
      case 'item':
        if (!item.pair) return row(item, ids)
        return (
          <MenuRow key={item.id}>
            {row(item, ids)}
            {row(item.pair, ids, true)}
          </MenuRow>
        )
    }
  })
}

/**
 * A menu of `model`'s rows at page point `at`. `testId` names it and `rowIds` starts its rows' test
 * ids (the slide's menu by default; the slide panel's menu has its own).
 */
export function CanvasMenu({ at, model, label, onClose, testId = 'slides-context-menu', rowIds = 'slides-cm-' }: { at: { x: number; y: number }; model: MenuModel; label: string; onClose: () => void; testId?: string; rowIds?: string }) {
  const point = useMemo(() => ({ x: at.x, y: at.y }), [at.x, at.y])
  return (
    <ContextMenu at={point} onClose={onClose} label={label} testId={testId} holdFocus={textSink} closeOnViewChange ownKeys>
      {model.bar.length ? (
        <>
          <MenuRow label={label}>{model.bar.map((action) => row(action, rowIds, true))}</MenuRow>
          <MenuSeparator />
        </>
      ) : null}
      {entries(model.entries, rowIds)}
    </ContextMenu>
  )
}

type TableFacts = { id: number; canMerge: boolean; canSplit: boolean }

/** The context menu for `menu`, with the editor's commands and views behind its rows. */
export function SlideContextMenu({ menu, onClose, onFormat }: { menu: OpenMenu; onClose: () => void; onFormat: (target: ContextTarget) => void }) {
  const slides = useSlides()
  const { t, enabled, query, facts, format, view } = slides
  const picture = usePicturePick()
  const [table, setTable] = useState<TableFacts | null>(null)
  useEffect(() => {
    if (menu.menu !== 'cell') return
    let stale = false
    void query<TableFacts>('table.state').then((state) => {
      if (!stale && state && typeof state.id === 'number') setTable({ id: state.id, canMerge: state.canMerge === true, canSplit: state.canSplit === true })
    })
    return () => {
      stale = true
    }
  }, [menu, query])
  const model = menuModel(menu, {
    t,
    enabled,
    run: (id, params) => void slides.run(id, params ?? {}),
    linkShortcut: isMac() ? '⌘K' : 'Ctrl+K',
    link: () => slides.setLinking(true),
    formatObject: () => onFormat(menu),
    changePicture: picture.can
      ? () => {
          void picture.pick().then((picked) => {
            if (picked) void slides.run('image.change', picked)
          })
        }
      : null,
    newComment: slides.canNewComment ? () => void slides.newComment() : null,
    layouts: facts.layouts,
    format,
    view,
    table,
    backgrounds: (pick) => <ColorGrid onPick={pick} testId="slides-cm-backgrounds" />,
    readOnly: slides.host.readOnly === true,
  })
  return <CanvasMenu at={menu.client} model={model} label={t('cm.label')} onClose={onClose} />
}
