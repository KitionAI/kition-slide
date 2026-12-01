import { useMemo } from 'react'
import { CommentsPanel } from '@kition/sdk/editor'
import { useSlides, type CommentAnchor } from './slides'

/**
 * The comments pane (Kit Standard 2.0 rule M23): the slide's threads in kit-editor's `CommentsPanel`.
 * A person who may comment opens threads on the selected shape or the slide, replies, resolves,
 * and deletes their own comments; who may do what comes from the host's `document.comments`.
 */
export function CommentsPane() {
  const slides = useSlides()
  const { t, threads, comment, access, activeThread, setActiveThread, pendingComment, setPendingComment, run } = slides
  const labels = useMemo(
    () => ({
      title: t('comments.title'),
      empty: t('comments.empty'),
      newComment: t('comments.new'),
      placeholder: t('comments.placeholder'),
      replyPlaceholder: t('comments.replyPlaceholder'),
      send: t('comment'),
      reply: t('reply'),
      cancel: t('cancel'),
      resolve: t('resolve'),
      reopen: t('comments.reopen'),
      delete: t('delete'),
      resolved: t('comments.resolved'),
    }),
    [t],
  )
  const panelAnchor = (anchor: CommentAnchor) => ({
    ids: [anchor.object],
    point: { x: anchor.x, y: anchor.y },
    label: t(anchor.shape != null ? 'comments.onShape' : 'comments.onSlide', { slide: anchor.slide + 1 }),
  })
  // A failed write (refused, or the document closed) leaves the threads as the engine has them.
  const write = (id: Parameters<typeof comment>[0], params: Record<string, unknown>) => comment(id, params).catch(() => null)
  const panelThreads = threads.map((thread) => ({ ...thread, anchor: panelAnchor(thread.anchor) }))
  const history = access.othersReadOnly ? panelThreads.filter((thread) => !access.me || thread.comments[0]?.author !== access.me) : []
  const selectThread = (id: string) => {
    setActiveThread(id)
    const thread = threads.find((item) => item.id === id)
    if (thread && thread.slide !== slides.session.state?.current) void run('slide.go', { index: thread.slide })
  }
  return (
    <>
      <CommentsPanel
        threads={panelThreads.filter((thread) => !history.includes(thread))}
        me={access.me}
        canComment={access.canComment}
        newThread={pendingComment && panelAnchor(pendingComment)}
        onNew={slides.canNewComment ? slides.newComment : undefined}
        selected={activeThread}
        labels={labels}
        testId="slides-comments"
        onSelect={selectThread}
        onCancelNew={() => setPendingComment(null)}
        onAdd={async (_, body) => {
          const at = pendingComment
          if (!at) return
          const added = await write('comment.add', { text: body, slide: at.slide, x: at.x, y: at.y, ...(at.shape != null ? { id: at.shape } : {}) })
          setPendingComment(null)
          if (added?.thread) setActiveThread(added.thread)
        }}
        onReply={(thread, body) => void write('comment.reply', { thread, text: body })}
        onResolve={(thread, resolved) => void write('comment.resolve', { thread, resolved })}
        onDelete={(thread, id) => void write('comment.delete', { thread, comment: id })}
      />
      {history.length > 0 && (
        <CommentsPanel threads={history} me={access.me} canComment={false} selected={activeThread} onSelect={selectThread}
          labels={{ ...labels, title: t('comments.history') }} testId="slides-comments-history" />
      )}
    </>
  )
}
