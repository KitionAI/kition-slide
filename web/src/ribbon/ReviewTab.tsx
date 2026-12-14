import { AccessibilityIcon as Accessibility, ArrowLeftIcon as ArrowLeft, ArrowRightIcon as ArrowRight, MessageSquareIcon as MessageSquare, MessageSquarePlusIcon as MessageSquarePlus, SpellCheckIcon as SpellCheck, TrashIcon as Trash2 } from '@kition/tessera/icons/react'
import { RibbonButton, RibbonGroup, RibbonStack, useFrameComments } from '@kition/sdk/editor'
import { useSlides } from '../slides'
import { CommandButton } from './common'

export function ReviewTab() {
  const { view, t, run, newComment, canNewComment, commenter, enabled, hostComments } = useSlides()
  const comments = useFrameComments()
  // Previous and Next go from the selected thread (else from the current slide) and select the one they reach.
  const step = async (command: 'comment.previous' | 'comment.next') => {
    const reached = (await run(command, comments?.selected ? { id: comments.selected } : {})) as { id?: string } | null
    if (reached?.id) comments?.select(String(reached.id))
  }
  return <>
    <RibbonGroup label={t('group.proofing')} icon={SpellCheck}>
      <RibbonButton icon={SpellCheck} label={t('spelling')} size="large" onClick={() => view.setPane('spelling')} />
    </RibbonGroup>
    <RibbonGroup label={t('group.accessibility')} icon={Accessibility}><RibbonButton icon={Accessibility} label={t('accessibility')} size="large" onClick={() => view.setPane('accessibility')} /></RibbonGroup>
    <RibbonGroup label={t('group.comments')} icon={MessageSquare}>
      <RibbonButton icon={MessageSquarePlus} label={t('comment')} size="large" disabled={!canNewComment} onClick={() => void newComment()} data-testid="slides-new-comment" />
      {commenter || hostComments.active ? null : <CommandButton command="comment.delete" icon={Trash2} label={t('deleteAllComments')} size="large" params={{ all: true }} />}
      <RibbonStack>
        <RibbonButton icon={ArrowLeft} label={t('previousComment')} disabled={!enabled('comment.previous') || !comments?.threads.length} onClick={() => void step('comment.previous')} data-testid="slides-comment-previous" />
        <RibbonButton icon={ArrowRight} label={t('nextComment')} disabled={!enabled('comment.next') || !comments?.threads.length} onClick={() => void step('comment.next')} data-testid="slides-comment-next" />
      </RibbonStack>
      {/* The frame's comments panel (`view.comments`), as its comments button toggles it. */}
      <RibbonButton icon={MessageSquare} label={t('showComments')} size="large" disabled={!comments?.available} pressed={comments?.shown === true} onClick={() => void run('view.comments')} data-testid="slides-show-comments" />
    </RibbonGroup>
  </>
}
