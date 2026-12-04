/**
 * The File menu's rows for the slides' other format (the kit's own rows, not engine commands; owner
 * decision S3, 2026-12-03): with a `.pptx` open, Save as Kition Presentation writes a `.kslide`
 * beside it; with a `.kslide` open, Export › PowerPoint Presentation writes a `.pptx` (its media in
 * `ppt/media/`, its comments as PowerPoint comments, with the document id). The slides open stay as
 * they are. Each row is the extension it writes.
 */
export const COPY_ROWS: ReadonlyMap<string, string> = new Map([
  ['file.saveAsKslide', 'kslide'],
  ['file.exportPptx', 'pptx'],
])

type Row = { label: string; command: string } | { label: string; rows: readonly Row[] }

/** The copy rows for the slides at `path`: by its extension. */
export function copyRows(path: string, t: (key: string) => string): Row[] {
  const ext = path.slice(path.lastIndexOf('.') + 1).toLowerCase()
  if (['pptx', 'potx', 'ppsx'].includes(ext)) return [{ label: t('saveAsKslide'), command: 'file.saveAsKslide' }]
  if (ext === 'kslide') return [{ label: t('exportAs'), rows: [{ label: t('powerPointPresentation'), command: 'file.exportPptx' }] }]
  return []
}

/** The copy's workspace path: in the slides' folder, named after them, with `extension`. */
export function copyPath(documentPath: string, documentName: string, extension: string): string {
  const folder = documentPath.includes('/') ? documentPath.slice(0, documentPath.lastIndexOf('/') + 1) : ''
  const own = documentPath.slice(documentPath.lastIndexOf('/') + 1) || documentName
  const stem = own.replace(/\.[^.]+$/, '').replace(/[\\/:*?"<>|]/g, '_').trim() || 'Slides'
  return `${folder}${stem}.${extension}`
}
