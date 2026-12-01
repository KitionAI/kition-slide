import { AccessibilityIcon as Accessibility, LanguagesIcon as Languages, MessageSquareIcon as MessageSquare, MessageSquarePlusIcon as MessageSquarePlus, SpellCheckIcon as SpellCheck, TrashIcon as Trash2, BookOpenIcon as BookOpen } from '@kition/tessera/icons/react'
import { RibbonButton, RibbonGroup, useFrameComments } from '@kition/sdk/editor'
import { useSlides } from '../slides'
import { CommandButton } from './common'

export function ReviewTab() {
  const { view, t, run, newComment, canNewComment, commenter } = useSlides()
  const comments = useFrameComments()
  return <>
    <RibbonGroup label={t('group.proofing')} icon={SpellCheck}>
      <RibbonButton icon={SpellCheck} label={t('spelling')} size="large" onClick={() => view.setPane('spelling')} />
      <RibbonButton icon={BookOpen} label={t('thesaurus')} size="large" disabled />
    </RibbonGroup>
    <RibbonGroup label={t('group.accessibility')} icon={Accessibility}><RibbonButton icon={Accessibility} label={t('accessibility')} size="large" onClick={() => view.setPane('accessibility')} /></RibbonGroup>
    <RibbonGroup label={t('group.language')} icon={Languages}>
      <RibbonButton icon={Languages} label={t('translate')} size="large" disabled />
      <RibbonButton icon={Languages} label={t('language')} size="large" disabled />
    </RibbonGroup>
    <RibbonGroup label={t('group.comments')} icon={MessageSquare}>
      <RibbonButton icon={MessageSquarePlus} label={t('comment')} size="large" disabled={!canNewComment} onClick={() => void newComment()} data-testid="slides-new-comment" />
      {commenter ? null : <CommandButton command="comment.delete" icon={Trash2} label={t('deleteAllComments')} size="large" params={{ all: true }} />}
      {/* The frame's comments panel (`view.comments`), as its comments button toggles it. */}
      <RibbonButton icon={MessageSquare} label={t('showComments')} size="large" disabled={!comments?.available} pressed={comments?.shown === true} onClick={() => void run('view.comments')} data-testid="slides-show-comments" />
    </RibbonGroup>
  </>
}
